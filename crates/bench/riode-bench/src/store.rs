use fjall::{CompressionType, Database, Keyspace, KeyspaceCreateOptions, PersistMode};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    },
};

/// The database schema a run is written with, bumped whenever a stored record changes shape.
///
/// `FrameRecord` is postcard-encoded, which is positional and therefore not forwards- or
/// backwards-compatible: adding a column makes every chunk written before it undecodable. The version
/// is what turns that from a corrupt read into a refusal with a sentence, so 4 → 5 was the three
/// work counters `merged_draws`, `culled_draws` and `replayed_vertices`. An older store keeps its
/// numbers; it just cannot be read by this binary, and the message says so.
const SCHEMA_VERSION: u32 = 5;
const CHUNK_SIZE: usize = 256;

/// Process-wide operation counters for read-path analysis.
///
/// Enabled by `RIODE_BENCH_DEBUG_OPS=1`; cumulative totals are written to
/// stderr whenever a `BenchStore` drops, so the last line of a command holds
/// the full cost of that invocation. Counters are always incremented (two
/// relaxed atomics per read) so enabling the env var never changes behavior.
#[derive(Default)]
struct OpCounters {
    opens: AtomicU64,
    drops: AtomicU64,
    list_runs: AtomicU64,
    status_reads: AtomicU64,
    metadata_reads: AtomicU64,
    summary_reads: AtomicU64,
    frame_chunk_decodes: AtomicU64,
    event_chunk_decodes: AtomicU64,
}

static OPS: OpCounters = OpCounters {
    opens: AtomicU64::new(0),
    drops: AtomicU64::new(0),
    list_runs: AtomicU64::new(0),
    status_reads: AtomicU64::new(0),
    metadata_reads: AtomicU64::new(0),
    summary_reads: AtomicU64::new(0),
    frame_chunk_decodes: AtomicU64::new(0),
    event_chunk_decodes: AtomicU64::new(0),
};

fn ops_debug_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("RIODE_BENCH_DEBUG_OPS").as_deref() == Ok("1"))
}

fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// Fjall-backed benchmark run store.
///
/// Raw samples are stored as bounded postcard-encoded chunks; metadata and
/// summaries remain JSON bytes so they are easy to inspect.
#[derive(Clone, Copy)]
struct ChunkKey<'a> {
    kind: u8,
    run_id: &'a str,
    chunk_id: u64,
}

pub struct BenchStore {
    db: Database,
    meta: Keyspace,
    runs: Keyspace,
    frames: Keyspace,
    events: Keyspace,
    /// Load climbs: one JSON record per climb, keyed by its own ID.
    ///
    /// A climb is not a run — it is a sequence of runs at rising load, and the number it exists to
    /// keep is where the sequence stopped. Storing it beside the runs it cites keeps the frontier
    /// with the evidence instead of in a report someone has to regenerate.
    climbs: Keyspace,
}

impl BenchStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, String> {
        let db = Database::builder(root.as_ref())
            .open()
            .map_err(|error| format!("open benchmark Fjall database: {error}"))?;
        let meta = open_keyspace(&db, "meta", CompressionType::None)?;
        let runs = open_keyspace(&db, "runs", CompressionType::None)?;
        let frames = open_keyspace(&db, "frames", CompressionType::Lz4)?;
        let events = open_keyspace(&db, "events", CompressionType::Lz4)?;
        let climbs = open_keyspace(&db, "climbs", CompressionType::None)?;
        let store = Self {
            db,
            meta,
            runs,
            frames,
            events,
            climbs,
        };
        store.initialize_schema()?;
        count(&OPS.opens);
        Ok(store)
    }

    fn initialize_schema(&self) -> Result<(), String> {
        match self.meta.get(b"schema_version").map_err(db_error)? {
            Some(version) => {
                let found = decode_version(&version)?;
                if found != SCHEMA_VERSION {
                    return Err(format!(
                        "benchmark database schema {found} is unsupported; expected schema {SCHEMA_VERSION}"
                    ));
                }
            }
            None => {
                // A store that already holds data but no version predates the key or lost it.
                // Stamping today's version on it would decode those chunks with today's layout —
                // the one failure the constant exists to prevent — so say so and stop.
                let mut populated = false;
                for keyspace in [&self.runs, &self.frames, &self.events, &self.climbs] {
                    if keyspace.iter().next().is_some() {
                        populated = true;
                        break;
                    }
                }
                if populated {
                    return Err(format!(
                        "benchmark database holds records but no schema_version; its layout is \
                         unknown, and reading it as schema {SCHEMA_VERSION} would mis-decode it"
                    ));
                }
                self.meta
                    .insert(b"schema_version", SCHEMA_VERSION.to_be_bytes())
                    .map_err(db_error)?;
                self.db.persist(PersistMode::SyncAll).map_err(db_error)?;
            }
        }
        Ok(())
    }

    pub fn ensure_run(&self, run_id: &str) -> Result<(), String> {
        validate_run_id(run_id)?;
        let metadata_key = run_key(run_id, b"metadata");
        let status_key = run_key(run_id, b"status");
        if let Some(status) = self.runs.get(&status_key).map_err(db_error)? {
            if status.as_ref() != b"recording" {
                return Err(format!(
                    "run {run_id:?} already exists with status {:?}",
                    String::from_utf8_lossy(&status)
                ));
            }
        }
        if self.runs.get(&metadata_key).map_err(db_error)?.is_none() {
            self.runs.insert(&metadata_key, b"{}").map_err(db_error)?;
        }
        if self.runs.get(&status_key).map_err(db_error)?.is_none() {
            self.runs
                .insert(&status_key, b"recording")
                .map_err(db_error)?;
            self.db.persist(PersistMode::SyncAll).map_err(db_error)?;
        }
        Ok(())
    }

    pub fn put_metadata(&self, run_id: &str, metadata_json: &[u8]) -> Result<(), String> {
        validate_run_id(run_id)?;
        serde_json::from_slice::<serde_json::Value>(metadata_json)
            .map_err(|error| format!("invalid run metadata JSON: {error}"))?;
        self.runs
            .insert(run_key(run_id, b"metadata"), metadata_json)
            .map_err(db_error)
    }

    pub fn metadata(&self, run_id: &str) -> Result<Vec<u8>, String> {
        count(&OPS.metadata_reads);
        self.get_run_value(run_id, b"metadata")
    }

    pub fn summary(&self, run_id: &str) -> Result<Vec<u8>, String> {
        count(&OPS.summary_reads);
        self.get_run_value(run_id, b"summary")
    }

    pub fn status(&self, run_id: &str) -> Result<String, String> {
        count(&OPS.status_reads);
        let value = self.get_run_value(run_id, b"status")?;
        String::from_utf8(value).map_err(|error| format!("invalid run status: {error}"))
    }

    pub fn list_runs(&self) -> Result<Vec<String>, String> {
        count(&OPS.list_runs);
        let mut run_ids = Vec::new();
        for entry in self.runs.iter() {
            let key = entry.key().map_err(db_error)?;
            if let Some(run_id) = key.strip_suffix(b"\0metadata") {
                let run_id = std::str::from_utf8(run_id)
                    .map_err(|error| format!("invalid UTF-8 run ID in database: {error}"))?;
                run_ids.push(run_id.to_owned());
            }
        }
        run_ids.sort();
        Ok(run_ids)
    }

    fn get_run_value(&self, run_id: &str, suffix: &[u8]) -> Result<Vec<u8>, String> {
        validate_run_id(run_id)?;
        self.runs
            .get(run_key(run_id, suffix))
            .map_err(db_error)?
            .map(|value| value.to_vec())
            .ok_or_else(|| format!("run {run_id:?} has no {}", String::from_utf8_lossy(suffix)))
    }

    pub fn write_frame_chunk<T: Serialize>(
        &self,
        run_id: &str,
        chunk_id: u64,
        frames: &[T],
    ) -> Result<(), String> {
        self.write_chunk(
            &self.frames,
            ChunkKey {
                kind: b'F',
                run_id,
                chunk_id,
            },
            frames,
        )
    }

    pub fn write_event_chunk<T: Serialize>(
        &self,
        run_id: &str,
        chunk_id: u64,
        events: &[T],
    ) -> Result<(), String> {
        self.write_chunk(
            &self.events,
            ChunkKey {
                kind: b'E',
                run_id,
                chunk_id,
            },
            events,
        )
    }

    fn write_chunk<T: Serialize>(
        &self,
        keyspace: &Keyspace,
        key: ChunkKey<'_>,
        records: &[T],
    ) -> Result<(), String> {
        let ChunkKey {
            kind,
            run_id,
            chunk_id,
        } = key;
        validate_run_id(run_id)?;
        if records.is_empty() || records.len() > CHUNK_SIZE {
            return Err(format!(
                "invalid sample chunk length {}; expected 1..={CHUNK_SIZE}",
                records.len()
            ));
        }
        let value = postcard::to_stdvec(records)
            .map_err(|error| format!("encode benchmark sample chunk: {error}"))?;
        keyspace
            .insert(sample_key(run_id, kind, chunk_id), value)
            .map_err(db_error)
    }

    pub fn read_frame_chunks<T: DeserializeOwned>(
        &self,
        run_id: &str,
    ) -> Result<Vec<Vec<T>>, String> {
        self.read_chunks(&self.frames, b'F', run_id)
    }

    pub fn for_each_frame_chunk<T: DeserializeOwned>(
        &self,
        run_id: &str,
        mut visit: impl FnMut(Vec<T>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.for_each_chunk(&self.frames, b'F', run_id, &mut visit)
    }

    pub fn read_event_chunks<T: DeserializeOwned>(
        &self,
        run_id: &str,
    ) -> Result<Vec<Vec<T>>, String> {
        self.read_chunks(&self.events, b'E', run_id)
    }

    /// Load persisted frame samples through the typed run-query interface.
    pub fn frame_samples(&self, run_id: &str) -> Result<Vec<super::FrameRecord>, String> {
        Ok(self
            .read_frame_chunks(run_id)?
            .into_iter()
            .flatten()
            .collect())
    }

    /// Load persisted event samples through the typed run-query interface.
    pub fn event_samples(&self, run_id: &str) -> Result<Vec<super::EventRecord>, String> {
        Ok(self
            .read_event_chunks(run_id)?
            .into_iter()
            .flatten()
            .collect())
    }

    pub fn for_each_event_chunk<T: DeserializeOwned>(
        &self,
        run_id: &str,
        mut visit: impl FnMut(Vec<T>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.for_each_chunk(&self.events, b'E', run_id, &mut visit)
    }

    fn read_chunks<T: DeserializeOwned>(
        &self,
        keyspace: &Keyspace,
        kind: u8,
        run_id: &str,
    ) -> Result<Vec<Vec<T>>, String> {
        let mut chunks = Vec::new();
        self.for_each_chunk(keyspace, kind, run_id, &mut |chunk| {
            chunks.push(chunk);
            Ok(())
        })?;
        Ok(chunks)
    }

    fn for_each_chunk<T: DeserializeOwned>(
        &self,
        keyspace: &Keyspace,
        kind: u8,
        run_id: &str,
        visit: &mut impl FnMut(Vec<T>) -> Result<(), String>,
    ) -> Result<(), String> {
        validate_run_id(run_id)?;
        let prefix = sample_prefix(run_id, kind);
        for guard in keyspace.prefix(prefix) {
            let value = guard.value().map_err(db_error)?;
            count(if kind == b'F' {
                &OPS.frame_chunk_decodes
            } else {
                &OPS.event_chunk_decodes
            });
            let chunk = postcard::from_bytes::<Vec<T>>(&value)
                .map_err(|error| format!("decode benchmark sample chunk: {error}"))?;
            visit(chunk)?;
        }
        Ok(())
    }

    pub fn finish_run(
        &self,
        run_id: &str,
        summary_json: &[u8],
        dropped_records: u64,
    ) -> Result<(), String> {
        validate_run_id(run_id)?;
        if self.status(run_id)? != "recording" {
            return Err(format!("run {run_id:?} is not currently recording"));
        }
        serde_json::from_slice::<serde_json::Value>(summary_json)
            .map_err(|error| format!("invalid run summary JSON: {error}"))?;
        let status = if dropped_records == 0 {
            b"complete".as_slice()
        } else {
            b"incomplete".as_slice()
        };
        // Publish the summary and terminal status as one atomic database batch:
        // readers must never observe a complete run without its summary.
        let mut batch = self.db.batch();
        batch.insert(&self.runs, run_key(run_id, b"summary"), summary_json);
        batch.insert(&self.runs, run_key(run_id, b"status"), status);
        batch.commit().map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
    }

    pub fn fail_run(&self, run_id: &str, message: &str) -> Result<(), String> {
        validate_run_id(run_id)?;
        let failure = serde_json::json!({ "error": message });
        self.runs
            .insert(
                run_key(run_id, b"failure"),
                serde_json::to_vec(&failure).unwrap(),
            )
            .map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)?;
        self.runs
            .insert(run_key(run_id, b"status"), b"failed")
            .map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
    }

    pub fn remove_run(&self, run_id: &str) -> Result<(), String> {
        validate_run_id(run_id)?;
        let _ = self.status(run_id)?;
        let mut batch = self.db.batch();
        for (keyspace, prefix) in [
            (&self.runs, run_prefix(run_id)),
            (&self.frames, sample_prefix(run_id, b'F')),
            (&self.events, sample_prefix(run_id, b'E')),
        ] {
            for entry in keyspace.prefix(prefix) {
                batch.remove(keyspace, entry.key().map_err(db_error)?);
            }
        }
        batch.commit().map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
    }

    /// Store a climb record under `climb_id`, replacing any earlier one.
    pub fn put_climb(&self, climb_id: &str, record_json: &[u8]) -> Result<(), String> {
        validate_run_id(climb_id)?;
        serde_json::from_slice::<serde_json::Value>(record_json)
            .map_err(|error| format!("invalid climb record JSON: {error}"))?;
        self.climbs
            .insert(climb_id.as_bytes(), record_json)
            .map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
    }

    pub fn climb(&self, climb_id: &str) -> Result<Vec<u8>, String> {
        validate_run_id(climb_id)?;
        self.climbs
            .get(climb_id.as_bytes())
            .map_err(db_error)?
            .map(|value| value.to_vec())
            .ok_or_else(|| format!("no climb {climb_id:?} in this store"))
    }

    /// Every stored climb, oldest ID first: the IDs are timestamp-prefixed, so that is chronological.
    pub fn list_climbs(&self) -> Result<Vec<String>, String> {
        let mut climb_ids = Vec::new();
        for entry in self.climbs.iter() {
            let key = entry.key().map_err(db_error)?;
            climb_ids.push(
                std::str::from_utf8(&key)
                    .map_err(|error| format!("invalid UTF-8 climb ID in database: {error}"))?
                    .to_owned(),
            );
        }
        climb_ids.sort();
        Ok(climb_ids)
    }

    pub fn flush(&self) -> Result<(), String> {
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
    }
}

impl Drop for BenchStore {
    fn drop(&mut self) {
        if !ops_debug_enabled() {
            return;
        }
        let drops = OPS.drops.fetch_add(1, Ordering::Relaxed) + 1;
        eprintln!(
            "[bench-ops] drops={drops} opens={} list_runs={} status={} metadata={} summary={} frame_chunks={} event_chunks={}",
            OPS.opens.load(Ordering::Relaxed),
            OPS.list_runs.load(Ordering::Relaxed),
            OPS.status_reads.load(Ordering::Relaxed),
            OPS.metadata_reads.load(Ordering::Relaxed),
            OPS.summary_reads.load(Ordering::Relaxed),
            OPS.frame_chunk_decodes.load(Ordering::Relaxed),
            OPS.event_chunk_decodes.load(Ordering::Relaxed),
        );
    }
}

fn open_keyspace(
    db: &Database,
    name: &str,
    compression: CompressionType,
) -> Result<Keyspace, String> {
    db.keyspace(name, || {
        KeyspaceCreateOptions::default()
            .data_block_compression_policy(fjall::config::CompressionPolicy::all(compression))
    })
    .map_err(db_error)
}

fn decode_version(bytes: &[u8]) -> Result<u32, String> {
    let bytes: [u8; 4] = bytes
        .try_into()
        .map_err(|_| "benchmark database has malformed schema version".to_owned())?;
    Ok(u32::from_be_bytes(bytes))
}

fn validate_run_id(run_id: &str) -> Result<(), String> {
    if run_id.is_empty() || run_id.as_bytes().contains(&0) {
        return Err("run ID must be nonempty and cannot contain NUL".into());
    }
    Ok(())
}

fn run_key(run_id: &str, suffix: &[u8]) -> Vec<u8> {
    let mut key = run_id.as_bytes().to_vec();
    key.push(0);
    key.extend_from_slice(suffix);
    key
}

fn run_prefix(run_id: &str) -> Vec<u8> {
    let mut prefix = run_id.as_bytes().to_vec();
    prefix.push(0);
    prefix
}

fn sample_prefix(run_id: &str, kind: u8) -> Vec<u8> {
    let mut prefix = run_id.as_bytes().to_vec();
    prefix.push(0);
    prefix.push(kind);
    prefix
}

fn sample_key(run_id: &str, kind: u8, chunk_id: u64) -> Vec<u8> {
    let mut key = sample_prefix(run_id, kind);
    key.extend_from_slice(&chunk_id.to_be_bytes());
    key
}

fn db_error(error: fjall::Error) -> String {
    format!("benchmark Fjall operation failed: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn finishing_run_publishes_summary_with_terminal_status() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-finish-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = BenchStore::open(&root).unwrap();

        store.ensure_run("complete-run").unwrap();
        store
            .finish_run("complete-run", br#"{"dropped_records":0}"#, 0)
            .unwrap();
        assert_eq!(store.status("complete-run").unwrap(), "complete");
        assert_eq!(
            store.summary("complete-run").unwrap(),
            br#"{"dropped_records":0}"#
        );

        store.ensure_run("incomplete-run").unwrap();
        store
            .finish_run("incomplete-run", br#"{"dropped_records":1}"#, 1)
            .unwrap();
        assert_eq!(store.status("incomplete-run").unwrap(), "incomplete");
        assert_eq!(
            store.summary("incomplete-run").unwrap(),
            br#"{"dropped_records":1}"#
        );

        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_older_database_schema() {
        let root = std::env::temp_dir().join(format!(
            "riode-bench-v2-upgrade-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = Database::builder(&root).open().unwrap();
            let meta = db.keyspace("meta", KeyspaceCreateOptions::default).unwrap();
            let frames = db
                .keyspace("frames", KeyspaceCreateOptions::default)
                .unwrap();
            meta.insert(b"schema_version", 2u32.to_be_bytes()).unwrap();
            let frame = super::super::FrameRecord {
                frame_id: 9,
                total_ns: 123,
                ..Default::default()
            };
            frames
                .insert(
                    sample_key("old-run", b'F', 0),
                    postcard::to_stdvec(&vec![frame]).unwrap(),
                )
                .unwrap();
            db.persist(PersistMode::SyncAll).unwrap();
        }

        let error = match BenchStore::open(&root) {
            Ok(_) => panic!("older database schema unexpectedly opened"),
            Err(error) => error,
        };
        assert!(error.contains("unsupported; expected schema 5"));
        std::fs::remove_dir_all(root).unwrap();
    }
}

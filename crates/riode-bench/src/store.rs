use fjall::{CompressionType, Database, Keyspace, KeyspaceCreateOptions, PersistMode};
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

const SCHEMA_VERSION: u32 = 1;
const CHUNK_SIZE: usize = 256;

/// Fjall-backed benchmark run store.
///
/// Raw samples are stored as bounded postcard-encoded chunks; metadata and
/// summaries remain JSON bytes so they are easy to inspect and migrate.
pub struct BenchStore {
    db: Database,
    meta: Keyspace,
    runs: Keyspace,
    frames: Keyspace,
    events: Keyspace,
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
        let store = Self {
            db,
            meta,
            runs,
            frames,
            events,
        };
        store.initialize_schema()?;
        Ok(store)
    }

    fn initialize_schema(&self) -> Result<(), String> {
        let mut changed = false;
        match self.meta.get(b"schema_version").map_err(db_error)? {
            Some(version) => {
                let found = decode_version(&version)?;
                if found > SCHEMA_VERSION {
                    return Err(format!(
                        "benchmark database schema {found} is newer than supported schema {SCHEMA_VERSION}"
                    ));
                }
                if found < SCHEMA_VERSION {
                    self.meta
                        .insert(b"schema_version", SCHEMA_VERSION.to_be_bytes())
                        .map_err(db_error)?;
                    changed = true;
                }
            }
            None => {
                self.meta
                    .insert(b"schema_version", SCHEMA_VERSION.to_be_bytes())
                    .map_err(db_error)?;
                changed = true;
            }
        }
        if changed {
            self.db.persist(PersistMode::SyncAll).map_err(db_error)?;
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
        self.get_run_value(run_id, b"metadata")
    }

    pub fn summary(&self, run_id: &str) -> Result<Vec<u8>, String> {
        self.get_run_value(run_id, b"summary")
    }

    pub fn status(&self, run_id: &str) -> Result<String, String> {
        let value = self.get_run_value(run_id, b"status")?;
        String::from_utf8(value).map_err(|error| format!("invalid run status: {error}"))
    }

    pub fn list_runs(&self) -> Result<Vec<String>, String> {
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
        self.write_chunk(&self.frames, b'F', run_id, chunk_id, frames)
    }

    pub fn write_event_chunk<T: Serialize>(
        &self,
        run_id: &str,
        chunk_id: u64,
        events: &[T],
    ) -> Result<(), String> {
        self.write_chunk(&self.events, b'E', run_id, chunk_id, events)
    }

    fn write_chunk<T: Serialize>(
        &self,
        keyspace: &Keyspace,
        kind: u8,
        run_id: &str,
        chunk_id: u64,
        records: &[T],
    ) -> Result<(), String> {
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
        self.runs
            .insert(run_key(run_id, b"summary"), summary_json)
            .map_err(db_error)?;
        self.db.persist(PersistMode::SyncAll).map_err(db_error)?;
        let status = if dropped_records == 0 {
            b"complete".as_slice()
        } else {
            b"incomplete".as_slice()
        };
        self.runs
            .insert(run_key(run_id, b"status"), status)
            .map_err(db_error)?;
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

    pub fn flush(&self) -> Result<(), String> {
        self.db.persist(PersistMode::SyncAll).map_err(db_error)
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

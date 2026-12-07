// Responsibility: Proves a synced append reaches the sink exactly once, and that a failed sync is not an acknowledgement.

use super::*;

/// A sink that records what happened to it, so "did the sync run" is observable.
#[derive(Default)]
struct Recorder {
    bytes: Vec<u8>,
    syncs: usize,
    fail_sync: bool,
}

impl Sink for Recorder {
    fn seek_end(&mut self) -> std::io::Result<u64> {
        Ok(self.bytes.len() as u64)
    }

    fn write_frame(&mut self, frame: &[u8]) -> std::io::Result<()> {
        self.bytes.extend_from_slice(frame);
        Ok(())
    }

    fn sync(&mut self) -> std::io::Result<()> {
        if self.fail_sync {
            return Err(std::io::Error::other("medium gone"));
        }
        self.syncs += 1;
        Ok(())
    }
}

fn record() -> Record {
    Record::Complete {
        id: maio_core::AssetId::hash(b"frame", b"", "test"),
        meta: ArtifactMeta {
            source_hash: [1; 16],
            size: 4,
            completed_at_ms: 0,
        },
    }
}

/// Replay a byte stream by way of a real file, since `replay` reads a path.
fn replay_bytes(bytes: &[u8]) -> Replayed {
    let path = std::env::temp_dir().join(format!(
        "maio-journal-tests-{}-{}.maiodb",
        std::process::id(),
        bytes.len()
    ));
    std::fs::write(&path, bytes).expect("write replay fixture");
    let replayed = replay(&path).expect("replay");
    std::fs::remove_file(&path).ok();
    replayed
}

#[test]
fn a_buffered_append_never_syncs() {
    let mut sink = Recorder::default();
    let offset = append(&mut sink, &record(), false).expect("append");
    assert_eq!(offset, 0);
    assert_eq!(
        sink.syncs, 0,
        "Buffered must not pay for a sync it promised not to make"
    );

    let replayed = replay_bytes(&sink.bytes);
    assert_eq!(replayed.records.len(), 1);
    assert!(replayed.torn.is_none());
}

#[test]
fn a_synced_append_syncs_exactly_once() {
    let mut sink = Recorder::default();
    append(&mut sink, &record(), true).expect("append");
    assert_eq!(sink.syncs, 1, "one frame is one sync, not one per call site");
}

#[test]
fn a_failed_sync_is_not_an_acknowledgement() {
    let mut sink = Recorder {
        fail_sync: true,
        ..Recorder::default()
    };
    let error = append(&mut sink, &record(), true).expect_err("a failed sync is a failure");
    match error {
        MaioError::Io { context, .. } => assert_eq!(context, "journal sync"),
        other => panic!("expected the sync to be the failing step, got {other}"),
    }
}

#[test]
fn frames_append_and_replay_in_order() {
    let mut sink = Recorder::default();
    let first = append(&mut sink, &record(), false).expect("first");
    let second = append(&mut sink, &record(), false).expect("second");
    assert!(second > first, "the second frame starts after the first");

    let replayed = replay_bytes(&sink.bytes);
    assert_eq!(replayed.records.len(), 2);
    assert_eq!(
        replayed.len,
        sink.bytes.len() as u64,
        "the whole stream is valid"
    );
}

#[test]
fn a_torn_tail_is_not_a_record() {
    let mut sink = Recorder::default();
    append(&mut sink, &record(), false).expect("append");
    let written = sink.bytes.len();
    sink.bytes.truncate(written - 3);

    let replayed = replay_bytes(&sink.bytes);
    assert_eq!(replayed.records.len(), 0, "a half-written frame is not a record");
    assert_eq!(replayed.torn.map(|tail| tail.offset), Some(0));
    assert_eq!(replayed.len, 0);
}

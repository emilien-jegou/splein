// Responsibility: The bounded readers' gates — a peer chooses the content, never the cost.

use std::io::Cursor;

use super::*;

fn limits(max_record: u64, max_total: u64) -> ReadLimits {
    ReadLimits {
        max_record,
        max_total,
        max_records: 3,
    }
}

#[test]
fn a_record_over_the_limit_is_cut_and_reported() {
    let record = b"unterminated and much too long";
    let failure = read_record(&mut Cursor::new(record), limits(8, 1024))
        .expect_err("past the record cap");
    assert!(matches!(failure, ReadError::Overrun { limit: 8 }), "{failure:?}");
}

#[test]
fn a_record_exactly_at_the_limit_is_a_record() {
    // The cap is what it says: a value that fills it exactly must be admitted,
    // or the limit is a lie and every caller shaves a byte off it.
    let record = read_record(&mut Cursor::new(&b"12345678\n"[..]), limits(8, 1024)).expect("at the cap");
    assert_eq!(record.as_str(), "12345678");
}

#[test]
fn the_line_terminator_is_not_part_of_the_record() {
    let record = read_record(&mut Cursor::new(&b"a\r\nb\n"[..]), limits(64, 1024)).expect("two records");
    assert_eq!(record.as_str(), "a");
}

#[test]
fn an_empty_read_is_an_end_of_stream() {
    let failure = read_record(&mut Cursor::new(&b""[..]), limits(64, 1024)).expect_err("eof");
    let ReadError::Io(error) = failure else { panic!("{failure:?}") };
    assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn a_payload_over_the_total_is_refused_rather_than_truncated() {
    let failure = read_capped_to_string(Cursor::new(vec![b'x'; 16]), limits(64, 8)).expect_err("over");
    assert!(matches!(failure, ReadError::Overrun { limit: 8 }), "{failure:?}");

    let exact = read_capped_to_string(Cursor::new(vec![b'x'; 8]), limits(64, 8)).expect("at the cap");
    assert_eq!(exact.len(), 8);
}

#[test]
fn a_feed_drops_the_oldest_record_past_its_limit() {
    let mut feed = Vec::new();
    for index in 0..6 {
        push_capped(&mut feed, index, limits(64, 1024));
    }
    assert_eq!(feed, vec![3, 4, 5], "a window, never an archive");
}

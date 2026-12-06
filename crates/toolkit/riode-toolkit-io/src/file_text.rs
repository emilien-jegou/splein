// Responsibility: The one door for reading a caller-selected file, under a cap.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use riode_toolkit_common::{read_capped_to_string, ReadLimits};

/// What one caller-selected file may cost.
///
/// A config or a watched note is small by contract, so a megabyte is already
/// past any honest one — and it is two orders of magnitude under what a stray
/// read of a disk image or a log would take.
pub(crate) const FILE_LIMITS: ReadLimits = ReadLimits {
    max_record: 64 * 1024,
    max_total: 1024 * 1024,
    max_records: 1,
};

/// Reads `path` as text, refusing a file past the cap.
///
/// The metadata comes first, so an enormous file costs one `stat` instead of the
/// allocation the read would have made; the reader's own cap is the backstop for
/// a file that grew between the two. The error is a rendered message because
/// every caller in this crate surfaces it as text, not as a typed failure it
/// would have to unwrap back into one.
pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    let display = path.display();
    let metadata = std::fs::metadata(path).map_err(|error| format!("read {display}: {error}"))?;
    if metadata.len() > FILE_LIMITS.max_total {
        return Err(format!(
            "read {display}: {} bytes is over the {} byte limit",
            metadata.len(),
            FILE_LIMITS.max_total
        ));
    }
    let file = File::open(path).map_err(|error| format!("read {display}: {error}"))?;
    read_capped_to_string(BufReader::new(file), FILE_LIMITS)
        .map_err(|error| format!("read {display}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rio-read-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir.join(name)
    }

    #[test]
    fn an_oversized_file_is_refused_by_its_metadata() {
        let path = scratch("big.txt");
        let bytes = vec![b'x'; FILE_LIMITS.max_total as usize + 1];
        std::fs::write(&path, &bytes).expect("write");
        let failure = read_text(&path).expect_err("over the cap");
        assert!(failure.contains("over the"), "{failure}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_small_file_reads_back_whole() {
        let path = scratch("small.txt");
        std::fs::write(&path, "hello").expect("write");
        assert_eq!(read_text(&path).expect("read"), "hello");
        std::fs::remove_file(&path).ok();
    }
}

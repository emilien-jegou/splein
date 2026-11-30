// Responsibility: The freedesktop Trash spec — list, trash, restore, empty.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A home trash location (`$XDG_DATA_HOME/Trash`); per-volume trashes under
/// `.Trash-<uid>` are a future extension.
#[derive(Clone, Debug)]
pub struct Trash {
    root: PathBuf,
}

/// One entry in the trash.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrashEntry {
    /// The original absolute path (from the `.trashinfo` file).
    pub original_path: String,
    /// RFC-3339-ish deletion date (`2024-01-01T12:00:00`).
    pub deletion_date: String,
    /// The file inside `files/`.
    pub file_name: String,
}

impl Trash {
    /// The home trash root.
    pub fn home() -> Self {
        let data_home = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| {
                format!("{}/.local/share", std::env::var("HOME").unwrap_or_default())
            });
        Self::at(Path::new(&data_home).join("Trash"))
    }

    /// A trash at an explicit root (tests).
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// Lists the trashed entries, in filename order.
    pub fn list(&self) -> Vec<TrashEntry> {
        let Ok(read) = std::fs::read_dir(self.root.join("info")) else {
            return Vec::new();
        };
        let mut entries: Vec<TrashEntry> = read
            .filter_map(|item| item.ok())
            .map(|item| item.path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "trashinfo")
            })
            .filter_map(|path| self.read_info(&path))
            .collect();
        entries.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        entries
    }

    /// Moves a file or directory into the trash. Returns the entry name used.
    pub fn trash(&self, path: &Path) -> std::io::Result<TrashEntry> {
        std::fs::create_dir_all(self.root.join("files"))?;
        std::fs::create_dir_all(self.root.join("info"))?;
        let name = unique_name(&self.root.join("files"), path)?;
        // Canonicalize BEFORE the rename: after it, the source path is gone
        // and the .trashinfo would record a non-restorable relative path.
        let original_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        std::fs::rename(path, self.root.join("files").join(&name))?;
        let original_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let info = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            percent_encode(&original_path.to_string_lossy()),
            timestamp()
        );
        std::fs::write(self.root.join("info").join(format!("{name}.trashinfo")), info)?;
        Ok(TrashEntry {
            original_path: original_path.to_string_lossy().into_owned(),
            deletion_date: timestamp(),
            file_name: name,
        })
    }

    /// Restores an entry to its original path.
    pub fn restore(&self, entry: &TrashEntry) -> std::io::Result<()> {
        let target = PathBuf::from(&entry.original_path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(self.root.join("files").join(&entry.file_name), &target)?;
        std::fs::remove_file(
            self.root
                .join("info")
                .join(format!("{}.trashinfo", entry.file_name)),
        )?;
        Ok(())
    }

    /// Empties the trash: removes every file and info record.
    pub fn empty(&self) -> std::io::Result<()> {
        for sub in ["files", "info"] {
            let dir = self.root.join(sub);
            std::fs::create_dir_all(&dir)?;
            for item in std::fs::read_dir(&dir)?.filter_map(|i| i.ok()) {
                let path = item.path();
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
        }
        Ok(())
    }

    /// Reads one `.trashinfo` record; malformed records are skipped.
    fn read_info(&self, path: &Path) -> Option<TrashEntry> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut entry = TrashEntry {
            file_name: path.file_stem()?.to_string_lossy().into_owned(),
            ..Default::default()
        };
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("Path=") {
                entry.original_path = percent_decode(value);
            } else if let Some(value) = line.strip_prefix("DeletionDate=") {
                entry.deletion_date = value.to_string();
            }
        }
        if entry.original_path.is_empty() {
            return None; // no Path record: not restorable, not listed
        }
        Some(entry)
    }
}

fn unique_name(files_dir: &Path, source: &Path) -> std::io::Result<String> {
    let stem = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_string());
    let mut name = stem.clone();
    let mut counter = 1u32;
    while files_dir.join(&name).exists() {
        counter += 1;
        name = format!("{stem}.{counter}");
    }
    Ok(name)
}

fn timestamp() -> String {
    // Local-time-free, spec-legal minimal form: UTC date+time.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = now / 86_400;
    let secs = now % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm), UTC.
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn percent_decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let hi = bytes.next().unwrap_or(b'0');
            let lo = bytes.next().unwrap_or(b'0');
            let hex = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
            out.push(hex(hi) * 16 + hex(lo));
        } else {
            out.push(byte);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod trash_tests;

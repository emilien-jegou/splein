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
    ///
    /// `$XDG_DATA_HOME`, else `$HOME/.local/share`. A session with neither — a
    /// systemd unit, a container, `sudo -u`, a greeter — used to resolve to
    /// `/.local/share/Trash` because `HOME` defaulted to the empty string, so a
    /// privileged call would have littered the filesystem root. That is an error,
    /// not a location.
    pub fn home() -> std::io::Result<Self> {
        let explicit = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|dir| !dir.is_empty());
        if let Some(data_home) = explicit {
            return Ok(Self::at(Path::new(&data_home).join("Trash")));
        }
        let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "neither XDG_DATA_HOME nor HOME is set: no home trash to use",
            ));
        };
        Ok(Self::at(
            Path::new(&home).join(".local/share").join("Trash"),
        ))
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
        // Absolute WITHOUT resolving symlinks: the spec's `Path=` is the file
        // as it was before deletion — a trashed symlink must restore to its
        // own location, not to its target's.
        let original_path = absolute_path(path);
        // The info record goes down first: a rename that succeeds without a
        // matching .trashinfo would strand the file as an unlistable orphan.
        let info_path = self.root.join("info").join(format!("{name}.trashinfo"));
        let info = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            percent_encode(&original_path.to_string_lossy()),
            timestamp()
        );
        std::fs::write(&info_path, info)?;
        if let Err(error) = std::fs::rename(path, self.root.join("files").join(&name)) {
            std::fs::remove_file(&info_path).ok(); // no orphan record
            return Err(error);
        }
        Ok(TrashEntry {
            original_path: original_path.to_string_lossy().into_owned(),
            deletion_date: timestamp(),
            file_name: name,
        })
    }

    /// Restores an entry to its original path. Refuses to overwrite: the
    /// trash spec forbids clobbering a file now living at the original path.
    pub fn restore(&self, entry: &TrashEntry) -> std::io::Result<()> {
        let target = PathBuf::from(&entry.original_path);
        if target.symlink_metadata().is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("restore target exists: {}", target.display()),
            ));
        }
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

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    }
}

fn unique_name(files_dir: &Path, source: &Path) -> std::io::Result<String> {
    let file_name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_string());
    let source = Path::new(&file_name);
    // The trash spec puts the counter before the extension: foo.txt becomes
    // foo.2.txt, foo.3.txt, …
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.clone());
    let extension = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut name = format!("{stem}{extension}");
    let mut counter = 1u32;
    while files_dir.join(&name).exists() {
        counter += 1;
        name = format!("{stem}.{counter}{extension}");
    }
    Ok(name)
}

fn timestamp() -> String {
    // Spec: the local date and time of deletion, `YYYY-MM-DDThh:mm:ss`.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    // SAFETY: zeroed is valid for a `tm`; localtime_r fills our own struct
    // from libc's timezone data and cannot fail on a valid pointer.
    let mut broken: libc::tm = unsafe { std::mem::zeroed() };
// SAFETY: `broken` is a valid, fully-owned `tm` and `now` a valid time_t.
    unsafe { libc::localtime_r(&now, &mut broken) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        broken.tm_year + 1900,
        broken.tm_mon + 1,
        broken.tm_mday,
        broken.tm_hour,
        broken.tm_min,
        broken.tm_sec
    )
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

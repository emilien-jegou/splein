// Responsibility: The freedesktop Trash spec — list, trash, restore, empty.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::trash_path::{restore_target, TrashId};

/// A home trash location (`$XDG_DATA_HOME/Trash`); per-volume trashes under
/// `.Trash-<uid>` are a future extension.
#[derive(Clone, Debug)]
pub struct Trash {
    root: PathBuf,
}

/// One entry in the trash.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrashEntry {
    /// Which entry this is: the one door [`Trash::restore`] takes.
    pub id: TrashId,
    /// Where the entry claims to have come from — a *display* value read out of
    /// the record. A restore re-reads the record and checks it; this field
    /// cannot name a destination on its own.
    pub original_path: String,
    /// RFC-3339-ish deletion date (`2024-01-01T12:00:00`).
    pub deletion_date: String,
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
            .filter_map(|path| path.file_stem()?.to_string_lossy().parse::<TrashId>().ok())
            .filter_map(|id| self.read_info(&id))
            .collect();
        entries.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        entries
    }

    /// Moves a file or directory into the trash. Returns the entry name used.
    ///
    /// The name is not chosen by looking and then used by renaming: the record
    /// file *is* the claim. `claim_entry` creates `info/<id>.trashinfo` with
    /// `O_EXCL`, so two processes trashing `a.txt` at the same moment cannot
    /// both believe they hold `a.txt` — the loser gets `AlreadyExists` and takes
    /// the next counter. A rename that overwrites is only possible for a name
    /// this process claimed, which is why a lost entry needs no cleanup path
    /// beyond removing the claim on failure.
    pub fn trash(&self, path: &Path) -> std::io::Result<TrashEntry> {
        // Absolute WITHOUT resolving symlinks: the spec's `Path=` is the file
        // as it was before deletion — a trashed symlink must restore to its
        // own location, not to its target's.
        let original_path = absolute_path(path);
        let (name, mut record) = claim_entry(&self.root, path)?;
        let info_path = self.root.join("info").join(format!("{name}.trashinfo"));
        let info = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            percent_encode(&original_path.to_string_lossy()),
            timestamp()
        );
        // The record is flushed before the move: a rename that succeeds without
        // a readable record strands the file as an unlistable orphan, and a
        // record that is only in the page cache can lose that race to a crash.
        if let Err(error) = record.write_all(info.as_bytes()).and_then(|()| record.sync_all()) {
            drop(record);
            std::fs::remove_file(&info_path).ok(); // release the claim
            return Err(error);
        }
        drop(record);
        if let Err(error) = std::fs::rename(path, self.root.join("files").join(&name)) {
            std::fs::remove_file(&info_path).ok(); // no orphan record
            return Err(error);
        }
        Ok(TrashEntry {
            id: TrashId::from_str(&name).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("the trash issued a name it cannot read back: `{name}`"),
                )
            })?,
            original_path: original_path.to_string_lossy().into_owned(),
            deletion_date: timestamp(),
        })
    }

    /// Restores the entry `id` to the path its own record names.
    ///
    /// Takes the id and not the entry: an entry carries a recorded path, and a
    /// path read out of a file on disk is peer text. The record is re-read here
    /// and its `Path=` checked — absolute, no parent hop — so nothing a caller
    /// holds can decide where a file lands. Refuses to overwrite, because the
    /// spec forbids clobbering a file now living at the original path.
    pub fn restore(&self, id: &TrashId) -> std::io::Result<()> {
        let entry = self.read_info(id).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no trash entry `{id}`"),
            )
        })?;
        let target = restore_target(&entry.original_path)?;
        if target.symlink_metadata().is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("restore target exists: {}", target.display()),
            ));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(self.root.join("files").join(id.as_str()), &target)?;
        std::fs::remove_file(self.info_path(id))?;
        Ok(())
    }

    /// Where one entry's record lives. Private because an `info/` path is not
    /// something a caller should build by hand.
    fn info_path(&self, id: &TrashId) -> PathBuf {
        self.root.join("info").join(format!("{id}.trashinfo"))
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
    fn read_info(&self, id: &TrashId) -> Option<TrashEntry> {
        let text = std::fs::read_to_string(self.info_path(id)).ok()?;
        let mut entry = TrashEntry {
            id: id.clone(),
            original_path: String::new(),
            deletion_date: String::new(),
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

/// How many names a trash attempt will try before giving up. Bounded because the
/// loop is a retry over a contended directory, not a search: a trash holding ten
/// thousand entries all spelled `a.txt` is a broken trash root, not a busy one.
const MAX_CLAIMS: u32 = 10_000;

/// Claim an entry name by creating its record file exclusively.
///
/// The name and the claim are the same act: `O_EXCL` on
/// `info/<id>.trashinfo` is the only thing that decides who owns an id, so
/// there is no window between "the name is free" and "the name is mine". A
/// leftover `files/<id>` with no record — the two-step move interrupted by a
/// crash — is still skipped rather than overwritten, since the caller cannot
/// see it and would be writing over someone's earlier casualty.
fn claim_entry(root: &Path, source: &Path) -> std::io::Result<(String, std::fs::File)> {
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    std::fs::create_dir_all(&files_dir)?;
    std::fs::create_dir_all(&info_dir)?;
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
    for counter in 1..=MAX_CLAIMS {
        // Spec: the counter goes before the extension (foo.txt -> foo.2.txt).
        let name = if counter == 1 {
            format!("{stem}{extension}")
        } else {
            format!("{stem}.{counter}{extension}")
        };
        let record_path = info_dir.join(format!("{name}.trashinfo"));
        let record = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&record_path)
        {
            Ok(record) => record,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        if files_dir.join(&name).exists() {
            drop(record);
            std::fs::remove_file(&record_path).ok();
            continue;
        }
        return Ok((name, record));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        format!(
            "no free trash name for `{file_name}` after {MAX_CLAIMS} attempts"
        ),
    ))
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
            // A hex digit is a nibble: `to_digit` already answered `0..=15`.
            let hex = |b: u8| {
                let nibble = char::from(b).to_digit(16).unwrap_or(0);
                u8::try_from(nibble).unwrap_or(0)
            };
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

// Responsibility: The two paths the trash will act on — an entry id, and a restore target.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The name of one trashed entry, as the trash issued it.
///
/// Opaque because the only doors are [`Trash::list`](crate::trash::Trash::list)
/// and [`Trash::trash`](crate::trash::Trash::trash): it is exactly one normal
/// path component, checked when it is built, so a forged or deserialised value
/// cannot name `../..` or an absolute path. `files/<id>` and
/// `info/<id>.trashinfo` are the two places it is used, and neither can leave
/// the trash root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TrashId(String);

impl TrashId {
    /// The component, as `files/` and `info/` spell it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TrashId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for TrashId {
    type Err = std::io::Error;

    fn from_str(text: &str) -> std::io::Result<Self> {
        let mut components = Path::new(text).components();
        let single = matches!(components.next(), Some(Component::Normal(_)))
            && components.next().is_none();
        if !single {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not one component of a trash entry: `{text}`"),
            ));
        }
        Ok(Self(text.to_string()))
    }
}

impl TryFrom<String> for TrashId {
    type Error = std::io::Error;

    fn try_from(text: String) -> std::io::Result<Self> {
        Self::from_str(&text)
    }
}

impl From<TrashId> for String {
    fn from(id: TrashId) -> Self {
        id.0
    }
}

/// The path a `.trashinfo` record claims its entry came from, checked before a
/// restore acts on it.
///
/// A record is a file on disk, and a file on disk is peer text: it can name a
/// relative path, an absolute one somewhere else entirely, or one that walks out
/// with `..`. What a restore needs is a place to put a file back, so that is
/// what this returns — absolute, with no parent-directory hop and a name of its
/// own.
pub(crate) fn restore_target(recorded: &str) -> std::io::Result<PathBuf> {
    let path = Path::new(recorded);
    if !path.is_absolute() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("restore target is not absolute: `{recorded}`"),
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("restore target traverses: `{recorded}`"),
        ));
    }
    if path.file_name().is_none() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("restore target names no file: `{recorded}`"),
        ));
    }
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_exactly_one_normal_component() {
        assert_eq!("note.txt".parse::<TrashId>().expect("an id").as_str(), "note.txt");
        for text in ["", ".", "..", "../x", "a/b", "/abs"] {
            assert!(text.parse::<TrashId>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_restore_target_is_absolute_and_normal() {
        assert!(restore_target("/home/u/note.txt").is_ok());
        for recorded in ["relative/x", "", "/../etc/passwd", "/home/u/..", "/"] {
            let error = restore_target(recorded).expect_err(recorded);
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{recorded}");
        }
    }
}

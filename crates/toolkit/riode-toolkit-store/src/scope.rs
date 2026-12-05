// Responsibility: The three lifetimes a stored value can have, and where each lives.

use std::path::{Path, PathBuf};

/// How long a stored value lives.
///
/// The web has two of these (`localStorage`, `sessionStorage`); this project
/// needs the third because a hot reload is cheap and common here, so "state died
/// because I edited my shell" is a bug class with no web equivalent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// `$XDG_DATA_HOME/<shell>`: survives reload and restart, never evicted.
    Persistent,
    /// `$XDG_RUNTIME_DIR/<shell>`: survives a reload, dies with the process.
    Session,
    /// `$XDG_CACHE_HOME/<shell>`: evictable, losable, never authoritative.
    Cache,
}

impl Scope {
    /// Whether losing this scope's contents is a bug.
    pub fn is_durable(&self) -> bool {
        matches!(self, Scope::Persistent)
    }
}

/// Where the shell's scopes live.
#[derive(Clone, Debug)]
pub struct Paths {
    data: PathBuf,
    cache: PathBuf,
    session: PathBuf,
}

impl Paths {
    /// Resolves the three roots for this binary.
    ///
    /// The shell id is the executable's file name, so two shells never share a
    /// directory by accident — the failure mode being one shell reading
    /// another's settings.
    pub fn detect() -> Self {
        // An empty `PathBuf` here is not "no home": `PathBuf::new().join(".local/share")`
        // is *relative*, so a session without HOME — a systemd unit, a container, a
        // greeter — resolved `Persistent` against the working directory, wrote there,
        // and read it back as empty on the next launch. Without a home the absolute
        // temp fallback at least survives the process.
        let home = std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(PathBuf::from);
        let shell = shell_id();

        let data_root = std::env::var_os("XDG_DATA_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".local/share")))
            .unwrap_or_else(|| std::env::temp_dir().join(".local/share"));
        let cache_root = std::env::var_os("XDG_CACHE_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".cache")))
            .unwrap_or_else(std::env::temp_dir);
        let runtime_root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            data: data_root.join(&shell),
            cache: cache_root.join(&shell),
            session: runtime_root.join(&shell).join("session"),
        }
    }

    /// The directory backing `scope`.
    pub fn dir(&self, scope: Scope) -> &Path {
        match scope {
            Scope::Persistent => &self.data,
            Scope::Cache => &self.cache,
            Scope::Session => &self.session,
        }
    }
}

/// The shell id: the executable's name, or a stable fallback.
fn shell_id() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "riode".to_string())
}

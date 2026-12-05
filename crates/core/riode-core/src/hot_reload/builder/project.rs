// Responsibility: Resolves Cargo project layout, target paths, and active build profiles without hardcoded folder assumptions.

use bon::Builder;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Builder)]
pub struct ProjectLayout {
    pub package: String,
    pub example: Option<String>,
    pub manifest_path: PathBuf,
    pub workspace_root: PathBuf,
    pub watch_dir: PathBuf,
    pub lib_path: PathBuf,
}

impl ProjectLayout {
    /// The profile this host builds: `dev` for a debug host, else [`HOT_PROFILE`].
    pub fn current_profile() -> &'static str {
        if cfg!(debug_assertions) {
            "dev"
        } else {
            crate::hot_reload::HOT_PROFILE
        }
    }

    /// The target subdirectory [`Self::current_profile`] writes into.
    pub fn profile_dir() -> &'static str {
        crate::hot_reload::profile_dir(Self::current_profile())
    }

    pub fn auto_detect() -> Self {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let manifest_path = manifest_dir.join("Cargo.toml");
        let watch_dir = if manifest_dir.join("src").exists() {
            manifest_dir.join("src")
        } else {
            manifest_dir.clone()
        };

        let package = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| {
            manifest_dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "app".into())
        });

        let example = std::env::args()
            .position(|a| a == "--example")
            .and_then(|idx| std::env::args().nth(idx + 1));

        let workspace_root = discover_workspace_root(&manifest_dir);
        let lib_path = workspace_root
            .join("target")
            .join(Self::profile_dir())
            .join(crate::hot_reload::dylib_file_name(&package));

        Self {
            package,
            example,
            manifest_path,
            workspace_root,
            watch_dir,
            lib_path,
        }
    }
}

/// The workspace holding `start`, asked of cargo rather than guessed.
///
/// Cargo knows its own workspace root; walking ancestors for `Cargo.lock` or a
/// `target` directory guessed it, and guessed wrong whenever the target directory
/// lived elsewhere (`CARGO_TARGET_DIR`), the workspace committed no lock file, or
/// a nested crate carried its own `target/`. The ancestor walk stays as the
/// fallback for a machine where cargo cannot answer.
pub fn discover_workspace_root(start: &Path) -> PathBuf {
    locate_project(start).unwrap_or_else(|| ancestor_with_workspace_marker(start))
}

fn locate_project(start: &Path) -> Option<PathBuf> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = std::process::Command::new(cargo)
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(start)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let manifest = String::from_utf8(output.stdout).ok()?;
    Path::new(manifest.trim()).parent().map(Path::to_path_buf)
}

fn ancestor_with_workspace_marker(start: &Path) -> PathBuf {
    start
        .ancestors()
        .find(|dir| dir.join("Cargo.lock").exists() || dir.join("Cargo.toml").exists())
        .unwrap_or(start)
        .to_path_buf()
}

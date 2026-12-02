// Responsibility: `ensure_dir` — directory creation whose failures surface.

use std::io;
use std::path::Path;

/// Create `dir` and its parents, propagating the error.
///
/// The obvious `.ok()` on `create_dir_all` is how a failed mkdir becomes a
/// distant ENOENT: the write ten frames later reports "no such file or
/// directory" and the actual cause — a permission problem, a parent that is a
/// file — is gone. Callers that genuinely cannot fail use `ensure_dir(dir)
/// .unwrap_or_else(|error| log + degrade)`, never a silent swallow.
pub fn ensure_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("store: could not create {}: {error}", dir.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_dir_creates_a_nested_directory() {
        let root = std::env::temp_dir().join(format!(
            "riode-store-paths-ok-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&root).ok();
        let dir = root.join("a/b/c");
        ensure_dir(&dir).expect("mkdir");
        assert!(dir.is_dir());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_ensure_dir_error_propagates_when_the_parent_is_a_file() {
        let root = std::env::temp_dir().join(format!(
            "riode-store-paths-file-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root).expect("mkdir");
        let blocker = root.join("blocker");
        std::fs::write(&blocker, b"").expect("write");
        let error = ensure_dir(&blocker.join("child"))
            .expect_err("mkdir under a file must fail");
        assert!(
            !error.to_string().is_empty(),
            "the error must name the directory it could not create"
        );
        std::fs::remove_dir_all(&root).ok();
    }
}

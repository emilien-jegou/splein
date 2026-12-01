// Responsibility: Parses Makefile-style compiler depinfo (.d) files to extract exact source file closures.

use std::path::{Path, PathBuf};

/// Parses depinfo file contents into paths rooted at the build workspace.
pub fn parse_depinfo(contents: &str, workspace_root: &Path) -> Vec<PathBuf> {
    let collapsed = contents.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut files = Vec::new();
    let mut token = String::new();
    let mut chars = collapsed.chars().peekable();

    let flush = |token: &mut String, files: &mut Vec<PathBuf>| {
        if token.is_empty() || token == "\\" {
            token.clear();
            return;
        }
        if !token.ends_with(':') {
            let path = PathBuf::from(token.as_str());
            let path = if path.is_absolute() {
                path
            } else {
                workspace_root.join(path)
            };
            if !files.contains(&path) {
                files.push(path);
            }
        }
        token.clear();
    };

    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.peek() {
                Some(&next) if next != '\r' && next != '\n' => {
                    token.push(next);
                    chars.next();
                }
                _ => flush(&mut token, &mut files),
            },
            c if c.is_whitespace() => flush(&mut token, &mut files),
            _ => token.push(c),
        }
    }

    flush(&mut token, &mut files);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_dependencies_are_rooted_without_dropping_missing_sources() {
        let paths = parse_depinfo(
            "target: src/lib.rs src/not-created.rs",
            Path::new("/workspace"),
        );

        assert_eq!(
            paths,
            vec![
                PathBuf::from("/workspace/src/lib.rs"),
                PathBuf::from("/workspace/src/not-created.rs"),
            ]
        );
    }

    #[test]
    fn absolute_dependencies_are_preserved() {
        let paths = parse_depinfo("target: /shared/crate.rs", Path::new("/workspace"));

        assert_eq!(paths, vec![PathBuf::from("/shared/crate.rs")]);
    }
}

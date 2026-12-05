// Responsibility: Icon theme lookup — the freedesktop icon naming spec.

use std::path::{Path, PathBuf};

/// An icon theme: name lookups over its directories, falling back through
/// inherited themes to `hicolor`, then the bare `pixmaps` dir.
#[derive(Clone, Debug, Default)]
pub struct IconTheme {
    /// Theme name (`breeze-dark`); `hicolor` is the universal fallback.
    pub name: String,
    /// The dirs searched, in order: theme, inherited, hicolor, pixmaps.
    roots: Vec<PathBuf>,
}

const ICON_EXTENSIONS: [&str; 3] = ["svg", "png", "xpm"];

impl IconTheme {
    /// Builds a lookup over `icons_root` (`/usr/share/icons`-style).
    pub fn load(icons_root: &Path, name: &str) -> Self {
        Self::load_over(&[icons_root.to_path_buf()], name)
    }

    /// Builds a lookup over several icon roots, in priority order.
    ///
    /// The freedesktop spec puts icon themes under every `$XDG_DATA_DIRS` entry
    /// (`~/.local/share/icons`, `/usr/local/share/icons`, `/usr/share/icons`), so a
    /// theme a user installed in their home was invisible to a single hardcoded root.
    pub fn load_over(roots_in: &[PathBuf], name: &str) -> Self {
        let mut roots = Vec::new();
        let mut queue = std::collections::VecDeque::from(vec![name.to_string()]);
        let mut seen = std::collections::HashSet::new();
        while let Some(theme) = queue.pop_front() {
            if !seen.insert(theme.clone()) {
                continue;
            }
            let dirs: Vec<PathBuf> = roots_in
                .iter()
                .map(|root| root.join(&theme))
                .filter(|dir| dir.is_dir())
                .collect();
            if dirs.is_empty() {
                continue;
            }
            for dir in &dirs {
                if let Ok(text) = std::fs::read_to_string(dir.join("index.theme")) {
                    for inherits in inherits_of(&text) {
                        queue.push_back(inherits);
                    }
                }
            }
            roots.extend(dirs);
        }
        for root in roots_in {
            roots.push(root.join("hicolor"));
            roots.push(root.to_path_buf());
            // /usr/share/pixmaps is the legacy last resort
            if let Some(pixmaps) = root.parent().map(|parent| parent.join("pixmaps")) {
                roots.push(pixmaps);
            }
        }
        Self {
            name: name.to_string(),
            roots,
        }
    }

    /// The best file for an icon name: exact dir match first
    /// (`<root>/<size>/<category>/<name>.<ext>`), then flat files.
    pub fn path(&self, icon: &str) -> Option<PathBuf> {
        if icon.contains('/') {
            return PathBuf::from(icon).canonicalize().ok();
        }
        for root in &self.roots {
            if let Some(found) = search_tree(root, icon) {
                return Some(found);
            }
            // flat files (the pixmaps layout has no size dirs)
            for ext in ICON_EXTENSIONS {
                let flat = root.join(format!("{icon}.{ext}"));
                if flat.is_file() {
                    return Some(flat);
                }
            }
        }
        None
    }

    /// Whether the theme resolves this icon name.
    pub fn has(&self, icon: &str) -> bool {
        self.path(icon).is_some()
    }
}

/// Looks for `<root>/<size>/<category>/<name>.<ext>` (scalable first, then
/// the largest size), also trying the size dir itself for flat themes.
///
/// Size dirs are named per the icon theme spec: `48x48` (WIDTHxHEIGHT) or a
/// bare number; both must count, or every standard theme resolves only its
/// `scalable` icons.
fn search_tree(root: &Path, icon: &str) -> Option<PathBuf> {
    let mut sizes: Vec<(u32, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|item| item.ok())
        .map(|item| item.path())
        .filter(|path| path.is_dir())
        .map(|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let size = if name == "scalable" {
                u32::MAX
            } else {
                let width = name.split_once('x').map(|(w, _)| w).unwrap_or(name);
                width.parse().unwrap_or(0)
            };
            (size, path)
        })
        .filter(|(size, _)| *size > 0)
        .collect();
    sizes.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    for (_, size_dir) in sizes {
        let mut candidates = vec![size_dir.clone()];
        if let Ok(sub) = std::fs::read_dir(&size_dir) {
            let mut subdirs: Vec<PathBuf> = sub
                .filter_map(|item| item.ok())
                .map(|item| item.path())
                .filter(|path| path.is_dir())
                .collect();
            subdirs.sort();
            candidates.extend(subdirs);
        }
        for dir in candidates {
            for ext in ICON_EXTENSIONS {
                let file = dir.join(format!("{icon}.{ext}"));
                if file.is_file() {
                    return Some(file);
                }
            }
        }
    }
    None
}

/// Minimal index.theme reading: just the `Inherits` key of `[Icon Theme]`.
fn inherits_of(text: &str) -> Vec<String> {
    let mut in_theme = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_theme = line == "[Icon Theme]";
            continue;
        }
        if in_theme {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "Inherits" {
                    return value
                        .split(',')
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(String::from)
                        .collect();
                }
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
#[path = "icons_tests.rs"]
mod icons_tests;

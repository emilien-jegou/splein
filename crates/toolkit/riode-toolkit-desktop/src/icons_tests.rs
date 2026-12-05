//! Tests for icon theme lookup, over a synthetic icons root.

use crate::icons::IconTheme;
use std::fs;
use std::path::PathBuf;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("riode-icons-{tag}-{}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    fs::create_dir_all(root.join("breeze/scalable/apps")).expect("mkdir");
    fs::create_dir_all(root.join("breeze/22/apps")).expect("mkdir");
    fs::create_dir_all(root.join("hicolor/scalable/apps")).expect("mkdir");
    root
}

#[test]
fn an_icon_resolves_in_its_theme_before_hicolor() {
    let root = temp_root("resolve");
    fs::write(root.join("breeze/scalable/apps/firefox.svg"), "").expect("write");
    fs::write(root.join("hicolor/scalable/apps/firefox.svg"), "").expect("write");
    let theme = IconTheme::load(&root, "breeze");
    assert_eq!(
        theme.path("firefox"),
        Some(root.join("breeze/scalable/apps/firefox.svg"))
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn hicolor_is_the_fallback_and_pixmaps_the_last_resort() {
    let root = temp_root("fallback");
    fs::write(root.join("hicolor/scalable/apps/only-hicolor.svg"), "").expect("write");
    fs::create_dir_all(root.parent().unwrap().join("pixmaps")).expect("mkdir");
    fs::write(root.parent().unwrap().join("pixmaps/legacy.xpm"), "").expect("write");
    let theme = IconTheme::load(&root, "breeze");
    assert_eq!(
        theme.path("only-hicolor"),
        Some(root.join("hicolor/scalable/apps/only-hicolor.svg"))
    );
    assert_eq!(
        theme.path("legacy"),
        Some(root.parent().unwrap().join("pixmaps/legacy.xpm"))
    );
    fs::remove_dir_all(root.parent().unwrap().join("pixmaps")).ok();
    fs::remove_dir_all(&root).ok();
}

#[test]
fn inherited_themes_extend_the_search() {
    let root = temp_root("inherits");
    fs::create_dir_all(root.join("dark/scalable/apps")).expect("mkdir");
    fs::write(
        root.join("breeze/index.theme"),
        "[Icon Theme]\nName=Breeze\nInherits=dark\n",
    )
    .expect("write");
    fs::write(root.join("dark/scalable/apps/only-dark.svg"), "").expect("write");
    let theme = IconTheme::load(&root, "breeze");
    assert_eq!(
        theme.path("only-dark"),
        Some(root.join("dark/scalable/apps/only-dark.svg"))
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_path_icon_passes_through_and_missing_icons_are_none() {
    let root = temp_root("passthrough");
    let theme = IconTheme::load(&root, "breeze");
    // A path-shaped name resolves to the file itself — asserted against a file this
    // test owns, not against `/etc/hostname`, which does not exist on macOS or in a
    // minimal container.
    let marker = root.join("passthrough-marker.svg");
    fs::write(&marker, b"<svg/>").unwrap();
    assert_eq!(
        theme.path(&marker.to_string_lossy()),
        marker.canonicalize().ok()
    );
    assert!(theme.path("nonexistent-icon").is_none());
    assert!(!theme.has("nonexistent-icon"));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn spec_sized_directories_like_48x48_are_searched() {
    let root = temp_root("sized");
    fs::create_dir_all(root.join("breeze/48x48/apps")).expect("mkdir");
    fs::write(root.join("breeze/48x48/apps/zoom.svg"), "").expect("write");
    let theme = IconTheme::load(&root, "breeze");
    assert_eq!(
        theme.path("zoom"),
        Some(root.join("breeze/48x48/apps/zoom.svg")),
        "the spec's WIDTHxHEIGHT size dirs must count"
    );
    fs::remove_dir_all(&root).ok();
}

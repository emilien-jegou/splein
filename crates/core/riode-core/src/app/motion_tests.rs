// Responsibility: Proof that the desktop's animation preference is read from the files that hold it.

use super::reduced_motion_in;
use std::path::{Path, PathBuf};

fn config(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "riode-motion-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn write(root: &Path, relative: &str, body: &str) {
    let file = root.join(relative);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
    std::fs::write(file, body).expect("write");
}

#[test]
fn a_desktop_that_records_nothing_says_nothing() {
    let dir = config("silent");
    assert_eq!(reduced_motion_in(&dir), None, "an empty config asks for nothing");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn gtks_settings_ini_answers_with_animation_off() {
    let dir = config("gtk3");
    write(
        &dir,
        "gtk-3.0/settings.ini",
        "[Settings]\ngtk-enable-animations=false\n",
    );
    assert_eq!(reduced_motion_in(&dir), Some(true));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn gtks_settings_ini_answers_with_animation_on() {
    let dir = config("gtk3-on");
    write(
        &dir,
        "gtk-3.0/settings.ini",
        "[Settings]\ngtk-theme-name=Adwaita\ngtk-enable-animations=true\n",
    );
    assert_eq!(reduced_motion_in(&dir), Some(false));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_newer_gtk_ini_is_the_one_that_decides() {
    // A desktop that upgraded leaves the old ini behind, and the stale one must not win.
    let dir = config("gtk4");
    write(
        &dir,
        "gtk-3.0/settings.ini",
        "[Settings]\ngtk-enable-animations=true\n",
    );
    write(
        &dir,
        "gtk-4.0/settings.ini",
        "[Settings]\ngtk-enable-animations=0\n",
    );
    assert_eq!(reduced_motion_in(&dir), Some(true));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn kde_answers_through_its_duration_factor() {
    let dir = config("kde");
    write(&dir, "kdeglobals", "[KDE]\nAnimationDurationFactor=0\n");
    assert_eq!(reduced_motion_in(&dir), Some(true));

    let other = config("kde-on");
    write(&other, "kdeglobals", "[KDE]\nAnimationDurationFactor=1\n");
    assert_eq!(reduced_motion_in(&other), Some(false));

    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&other).ok();
}

#[test]
fn a_key_outside_its_section_is_not_the_setting() {
    // `gtk-enable-animations` is a `[Settings]` key. A stray line at the top of a file another
    // program owns is not an answer, and reading it as one would turn a comment into a preference.
    let dir = config("stray");
    write(
        &dir,
        "gtk-3.0/settings.ini",
        "gtk-enable-animations=false\n[Other]\ngtk-enable-animations=false\n",
    );
    assert_eq!(reduced_motion_in(&dir), None);
    std::fs::remove_dir_all(&dir).ok();
}

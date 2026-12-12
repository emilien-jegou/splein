// Responsibility: That an edit made by another process reaches a live signal once, and that a deletion or a
// broken file leaves the value alone.

use super::*;
use crate::scope::Scope;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riode-store-watch-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn an_edit_made_out_of_band_is_read_once_and_then_not_again() {
    let dir = scratch("edit");
    let store = Storage::at(dir.clone(), Scope::Persistent);
    store.write_json("audio.volume", &0.8_f32);
    store.flush();

    let mut watched = Watched::new(Rc::clone(&store), "audio.volume");
    assert_eq!(watched.poll::<f32>(), None, "nothing has moved yet");

    // Somebody opens the file in an editor and saves it. The bytes are the store's own shape, which is the
    // point: an external writer has to write what this key already means, not invent a format.
    std::fs::write(watched.path(), serde_json::to_vec(&0.25_f32).expect("json")).expect("edit");
    assert_eq!(watched.poll::<f32>(), Some(0.25));

    // One edit, one read: a poll that found nothing does not report the same value again.
    assert_eq!(watched.poll::<f32>(), None);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_deleted_or_unparseable_file_leaves_the_value_alone() {
    let dir = scratch("broken");
    let store = Storage::at(dir.clone(), Scope::Persistent);
    store.write_json("theme", &"dark".to_string());
    store.flush();
    let mut watched = Watched::new(Rc::clone(&store), "theme");

    // Garbage: reported as nothing, and rebased so it does not spin on the same bytes.
    std::fs::write(watched.path(), b"not json at all").expect("garbage");
    assert_eq!(watched.poll::<String>(), None);
    assert_eq!(watched.poll::<String>(), None, "and it is not retried every poll");

    // Gone: a deletion is not an empty value.
    std::fs::remove_file(watched.path()).expect("delete");
    assert_eq!(watched.poll::<String>(), None);
    assert_eq!(watched.poll::<String>(), None);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn our_own_flush_is_not_read_back_as_an_external_edit() {
    let dir = scratch("own-write");
    let store = Storage::at(dir.clone(), Scope::Persistent);
    store.write_json("ui.compact", &true);
    store.flush();
    let mut watched = Watched::new(Rc::clone(&store), "ui.compact");

    // The write-behind path rebases after its own write; nothing here may report a change because of it.
    store.write_json("ui.compact", &true);
    store.flush();
    watched.rebase();
    assert_eq!(watched.poll::<bool>(), None);
    std::fs::remove_dir_all(&dir).ok();
}

//! Batch 0: run this target with `-- --ignored` until Batch 1 fixes each invariant.

use std::fs;

use lectureright_core::note::{StudyNote, sample_study_note};
use lectureright_core::storage::Storage;
use tempfile::TempDir;

fn library() -> (TempDir, Storage, StudyNote) {
    let dir = tempfile::tempdir().unwrap();
    let store = Storage::at_root(dir.path().to_owned()).unwrap();
    let mut note = sample_study_note();
    note.id = "original".into();
    note.title = "Original lecture".into();
    store.save_note(&note, Some("Original transcript")).unwrap();
    (dir, store, note)
}

#[test]
#[ignore = "LR-001: move deletes the source before creating the destination"]
fn failed_move_preserves_original_on_restart() {
    let (dir, store, note) = library();
    let before = store.load_library();
    // A file in place of the module directory fails even under privileged test users.
    fs::write(dir.path().join("notes/blocked"), b"not a directory").unwrap();
    assert!(
        store
            .move_note_to_module(&note.id, "Blocked", None)
            .is_err()
    );
    drop(store);

    let reopened = Storage::at_root(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.load_library(), before);
    assert_eq!(reopened.load_note(&note.id).unwrap(), note);
    assert_eq!(
        reopened.load_transcript(&note.id).as_deref(),
        Some("Original transcript")
    );
}

#[test]
#[ignore = "LR-002: startup overwrites a damaged index"]
fn startup_preserves_corrupt_index_bytes() {
    let (dir, store, _) = library();
    drop(store);
    let path = dir.path().join("library.json");
    let damaged = br#"{"modules":[],"notes":["#;
    fs::write(&path, damaged).unwrap();

    let reopened = Storage::at_root(dir.path().to_owned()).unwrap();
    // Startup may report an error, but must leave the evidence intact.
    let _ = reopened.ensure_sample_note_if_empty();
    assert!(fs::read(path).unwrap() == damaged, "damaged index replaced");
}

#[test]
#[ignore = "LR-002: startup reseeds an intentionally empty library"]
fn deleting_last_note_survives_restart() {
    let (dir, store, note) = library();
    let empty = store.delete_note(&note.id).unwrap();
    assert!(empty.notes.is_empty());
    drop(store);

    let reopened = Storage::at_root(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.ensure_sample_note_if_empty().unwrap(), empty);
    assert_eq!(reopened.load_library(), empty);
}

#[test]
#[ignore = "LR-003: stale progress save discards a newer note"]
fn stale_progress_save_preserves_newer_note() {
    let (_dir, store, mut note) = library();
    let mut stale = store.load_library();
    let key = stale.notes[0].completion_key();
    note.id = "newer".into();
    note.title = "Second lecture".into();
    let latest = store.save_note(&note, None).unwrap();

    stale.toggle_completed(&key);
    let result = store.save_library(&stale);
    let after = store.load_library();
    assert_eq!(after.notes, latest.notes);
    assert_eq!(store.load_note(&note.id).unwrap(), note);
    if result.is_ok() {
        assert!(after.completed.contains(&key));
    } else {
        assert_eq!(after, latest, "a rejected write must not change the index");
    }
}

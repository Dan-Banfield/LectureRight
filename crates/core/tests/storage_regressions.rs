use lectureright_core::panopto::PanoptoSession;
use std::os::unix::fs::{PermissionsExt, symlink};

use std::fs;

use lectureright_core::note::{StudyNote, sample_study_note};
use lectureright_core::storage::{AppSettings, Storage};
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
fn failed_move_preserves_original_on_restart() {
    let (dir, store, note) = library();
    let before = store.load_library().unwrap();
    // A file in place of the module directory fails even under privileged test users.
    fs::write(dir.path().join("notes/blocked"), b"not a directory").unwrap();
    assert!(
        store
            .move_note_to_module(&note.id, "Blocked", None)
            .is_err()
    );
    drop(store);

    let reopened = Storage::at_root(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.load_library().unwrap(), before);
    assert_eq!(reopened.load_note(&note.id).unwrap(), note);
    assert_eq!(
        reopened.load_transcript(&note.id).as_deref(),
        Some("Original transcript")
    );
}

#[test]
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
fn staging_lookalikes_do_not_hide_existing_data() {
    let dir = tempfile::tempdir().unwrap();
    let store = Storage::at_root(dir.path().into()).unwrap();
    let module = dir.path().join("notes/module");
    fs::create_dir(&module).unwrap();
    for path in [
        module.join(".lr-abcdef.lrnote.json"),
        dir.path().join("transcripts/.lr-abcdef.txt"),
    ] {
        fs::write(&path, "existing data").unwrap();
        assert!(store.ensure_sample_note_if_empty().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "existing data");
        fs::remove_file(path).unwrap();
    }
    symlink("missing", module.join(".lr-abcdef")).unwrap();
    assert!(store.ensure_sample_note_if_empty().is_err());
    assert!(!dir.path().join("library.json").exists());
}

#[test]
fn deleting_last_note_survives_restart() {
    let (dir, store, note) = library();
    let empty = store.delete_note(&note.id).unwrap();
    assert!(empty.notes.is_empty());
    drop(store);

    let reopened = Storage::at_root(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.ensure_sample_note_if_empty().unwrap(), empty);
    assert_eq!(reopened.load_library().unwrap(), empty);
}

#[test]
fn stale_instances_apply_the_same_completion_intent_once() {
    let (dir, first, _) = library();
    let second = Storage::at_root(dir.path().into()).unwrap();
    let key = first.load_library().unwrap().notes[0].completion_key();
    for desired in [true, false] {
        let stale = second.load_library().unwrap();
        let requested = !stale.completed.contains(&key);
        assert_eq!(requested, desired);
        first.set_completed(&key, desired).unwrap();
        let updated = second.set_completed(&key, requested).unwrap();
        assert_eq!(updated.completed.contains(&key), desired);
        assert_eq!(first.load_library().unwrap(), updated);
    }
}

#[test]
fn stale_progress_save_preserves_newer_note() {
    let (_dir, store, mut note) = library();
    let stale = store.load_library().unwrap();
    let key = stale.notes[0].completion_key();
    note.id = "newer".into();
    note.title = "Second lecture".into();
    let latest = store.save_note(&note, None).unwrap();

    store.set_completed("session:unrelated", true).unwrap();
    store.set_completed(&key, true).unwrap();
    let after = store.load_library().unwrap();
    assert_eq!(after.notes, latest.notes);
    assert_eq!(store.load_note(&note.id).unwrap(), note);
    assert!(after.completed.contains(&key));
    assert!(after.completed.contains("session:unrelated"));
}

fn mode(path: impl AsRef<std::path::Path>) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn assert_blocked(store: &Storage, note: &StudyNote) {
    assert!(store.ensure_sample_note_if_empty().is_err());
    assert!(store.save_note(note, Some("overwrite")).is_err());
    assert!(
        store
            .move_note_to_module(&note.id, "Elsewhere", None)
            .is_err()
    );
    assert!(store.set_completed("note:original", true).is_err());
    assert!(store.rename_module("csc2032", "Elsewhere").is_err());
    assert!(store.delete_note(&note.id).is_err());
}

#[test]
fn unusable_indexes_block_all_normal_mutations() {
    for bytes in [
        b"{".as_slice(),
        br#"{"version":999,"notes":[],"modules":[]}"#,
        b"\xff",
        br#"{"notes":[],"modules":null}"#,
    ] {
        let (dir, _, note) = library();
        let path = dir.path().join("library.json");
        fs::write(&path, bytes).unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        assert_blocked(&store, &note);
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(
            fs::read_to_string(dir.path().join("transcripts/original.txt")).unwrap(),
            "Original transcript"
        );
    }
}

#[test]
fn unreadable_index_is_preserved() {
    let (dir, store, note) = library();
    let path = dir.path().join("library.json");
    let original = fs::read(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&path).is_err() {
        assert_blocked(&store, &note);
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_blocked(&store, &note);
    assert!(path.is_dir());
}

#[test]
fn explicit_rebuild_preserves_evidence_and_refuses_valid_indexes() {
    for missing in [true, false] {
        let (dir, store, note) = library();
        assert!(store.recover_library().is_err());
        let path = dir.path().join("library.json");
        if missing {
            fs::remove_file(&path).unwrap()
        } else {
            fs::write(&path, b"broken").unwrap()
        }
        assert_blocked(&store, &note);
        let rebuilt = store.recover_library().unwrap();
        assert_eq!(rebuilt.notes.len(), 1);
        assert_eq!(store.load_note(&note.id).unwrap(), note);
        if !missing {
            let backup = fs::read_dir(dir.path())
                .unwrap()
                .flatten()
                .find(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("library.damaged-")
                })
                .unwrap()
                .path();
            assert_eq!(mode(&backup), 0o600);
            assert_eq!(fs::read(backup).unwrap(), b"broken");
        }
    }
}

#[test]
fn concurrent_writer_is_denied_without_waiting() {
    let (dir, store, note) = library();
    let other = Storage::at_root(dir.path().into()).unwrap();
    let lock = fs::File::open(dir.path()).unwrap();
    lock.try_lock().unwrap();
    assert_blocked(&other, &note);
    drop(lock);
    other.set_completed("session:second", true).unwrap();
    let after = store.set_completed("session:first", true).unwrap();
    assert_eq!(after.completed.len(), 2);
}

#[test]
fn symlinks_never_redirect_reads_writes_or_permission_changes() {
    let (dir, store, note) = library();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim");
    fs::write(&victim, b"unrelated").unwrap();
    fs::set_permissions(&victim, fs::Permissions::from_mode(0o644)).unwrap();
    symlink(&victim, dir.path().join("settings.json")).unwrap();
    assert!(store.save_settings(&AppSettings::default()).is_err());
    symlink(outside.path(), dir.path().join("notes/elsewhere")).unwrap();
    assert!(
        store
            .move_note_to_module(&note.id, "Elsewhere", None)
            .is_err()
    );
    assert_eq!(store.load_note(&note.id).unwrap(), note);
    assert!(!outside.path().join("original.lrnote.json").exists());
    fs::remove_file(dir.path().join("notes/elsewhere")).unwrap();
    fs::remove_file(dir.path().join("library.json")).unwrap();
    symlink(&victim, dir.path().join("library.json")).unwrap();
    assert_blocked(&store, &note);
    assert!(store.recover_library().is_err());
    assert_eq!(mode(&victim), 0o644);
    assert_eq!(fs::read(&victim).unwrap(), b"unrelated");
    let link = dir.path().join("linked-root");
    symlink(outside.path(), &link).unwrap();
    assert!(Storage::at_root(link).is_err());
}

#[test]
fn private_creation_replacement_and_legacy_migration() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("lectureright");
    fs::create_dir_all(root.join("bin")).unwrap();
    for path in [parent.path(), &root, &root.join("bin")] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let store = Storage::at_root(root.clone()).unwrap();
    let mut note = sample_study_note();
    note.id = "private".into();
    let session = PanoptoSession::from_cookie_header("example.org", ".ASPXAUTH=test");
    for _ in 0..2 {
        store.save_session(&session).unwrap();
        store.save_settings(&AppSettings::default()).unwrap();
        store.save_note(&note, Some("private")).unwrap();
        for name in ["", "notes", "notes/csc2032", "transcripts"] {
            assert_eq!(mode(root.join(name)), 0o700);
        }
        for name in [
            "library.json",
            "session.json",
            "settings.json",
            "notes/csc2032/private.lrnote.json",
            "transcripts/private.txt",
        ] {
            let path = root.join(name);
            assert_eq!(mode(&path), 0o600);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        }
        Storage::at_root(root.clone())
            .unwrap()
            .load_library()
            .unwrap();
        for name in [
            "library.json",
            "session.json",
            "settings.json",
            "notes/csc2032/private.lrnote.json",
            "transcripts/private.txt",
        ] {
            assert_eq!(mode(root.join(name)), 0o600);
        }
    }
    assert_eq!(mode(parent.path()), 0o755);
    assert_eq!(mode(root.join("bin")), 0o755);
}

#[test]
fn cleanup_failure_keeps_committed_note_readable_and_retries() {
    let (dir, store, note) = library();
    let source = dir.path().join("notes/csc2032");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o500)).unwrap();
    let (moved, index) = store
        .move_note_to_module(&note.id, "Elsewhere", None)
        .unwrap();
    if source.join("original.lrnote.json").exists() {
        assert!(index.warning.is_some());
        assert_eq!(store.load_note(&note.id).unwrap(), moved);
        assert!(store.set_completed("note:original", true).is_err());
    }
    fs::set_permissions(&source, fs::Permissions::from_mode(0o700)).unwrap();
    let reopened = Storage::at_root(dir.path().into()).unwrap();
    assert_eq!(reopened.load_note(&note.id).unwrap(), moved);
    assert!(!source.join("original.lrnote.json").exists());
    assert!(!dir.path().join("pending.json").exists());
}

#[test]
fn same_slug_move_retains_the_published_note() {
    let (_dir, store, note) = library();
    let (moved, _) = store
        .move_note_to_module(&note.id, "CSC2032", None)
        .unwrap();
    assert_eq!(store.load_note(&note.id).unwrap(), moved);
    assert_eq!(
        store.load_transcript(&note.id).unwrap(),
        "Original transcript"
    );
}

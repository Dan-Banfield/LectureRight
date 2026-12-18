//! A durable undo record precedes any note/transcript replacement. The index
//! revision decides whether restart rolls back or finishes source cleanup.
use super::*;
use anyhow::ensure;

// A missing field must fail deserialization. Only an explicit null records absence.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    revision: String,
    #[serde(deserialize_with = "Option::deserialize")]
    previous: Option<String>,
    fresh: bool,
    id: String,
    module: String,
    #[serde(deserialize_with = "Option::deserialize")]
    source: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    old_note: Option<String>,
    change_transcript: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    old_transcript: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingRename {
    revision: String,
    #[serde(deserialize_with = "Option::deserialize")]
    previous: Option<String>,
    module: String,
    // Exact original JSON in index order, including any unrecognised fields.
    originals: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingDelete {
    revision: String,
    #[serde(deserialize_with = "Option::deserialize")]
    previous: Option<String>,
    deleted: NoteSummary,
}

// Keep interrupted single-note saves readable across upgrades.
#[derive(Deserialize)]
#[serde(untagged)]
enum Journal {
    Save(Pending),
    Delete(PendingDelete),
    Rename(PendingRename),
}

fn restore(path: &Path, old: Option<&str>) -> Result<()> {
    match old {
        Some(data) if files::read(path)?.as_deref() == Some(data) => {
            files::directory(path.parent().unwrap())?.sync_all()?;
            Ok(())
        }
        Some(data) => files::replace(path, data.as_bytes()),
        None => files::remove(path),
    }
}

impl Storage {
    pub(super) fn finish_pending(&self, mut current: Option<&mut LibraryIndex>) -> Result<()> {
        let path = self.root.join("pending.json");
        let Some(raw) = files::read(&path)? else {
            return Ok(());
        };
        files::directory(&self.root.join("notes"))?;
        let pending = match serde_json::from_str(&raw)? {
            Journal::Save(save) => save,
            Journal::Delete(delete) => {
                return self
                    .finish_delete(current.context("Missing index during deletion")?, delete);
            }
            Journal::Rename(rename) => {
                return self.finish_rename(current.context("Missing index during rename")?, rename);
            }
        };
        let target = self.note_path(&pending.module, &pending.id);
        let source = pending
            .source
            .as_ref()
            .map(|m| self.note_path(m, &pending.id));
        ensure!(
            !pending.id.is_empty()
                && !pending.module.is_empty()
                && !pending.revision.is_empty()
                && pending.previous.as_ref() != Some(&pending.revision)
                && (!pending.fresh || (pending.previous.is_none() && source.is_none()))
                && pending.old_note.is_some() == (source.as_ref() == Some(&target))
                && (pending.old_transcript.is_none()
                    || (pending.change_transcript && source.is_some())),
            "Inconsistent recovery journal"
        );
        let index = current.as_deref();
        let filename = slugify(&pending.id);
        let indexed = index.and_then(|i| i.notes.iter().find(|n| slugify(&n.id) == filename));
        ensure!(
            indexed.is_none_or(|n| n.id == pending.id),
            "Recovery journal conflicts with another note"
        );
        if index.and_then(|i| i.revision.as_ref()) == Some(&pending.revision) {
            let summary = indexed
                .filter(|n| n.module_id == pending.module)
                .context("Unexpected committed destination")?;
            let cleanup = (|| -> Result<()> {
                self.sync_index()?;
                if let Some(source) = source
                    && source != target
                {
                    self.read_note(summary)?;
                    files::remove(&source)?;
                    checkpoint("source removed")?;
                }
                files::remove(&path)?;
                checkpoint("journal removed")
            })();
            if let Err(err) = cleanup {
                current.take().unwrap().warning = Some(format!(
                    "Saved. Durability or cleanup needs attention: {err}"
                ));
            }
            return Ok(());
        }
        ensure!(
            index.is_none() == pending.fresh
                && index.and_then(|i| i.revision.clone()) == pending.previous
                && indexed.map(|n| &n.module_id) == pending.source.as_ref(),
            "Index disagrees with interrupted save"
        );
        if let Some(raw) = &pending.old_note {
            Self::parse_note(raw, &pending.id)
                .context("Invalid note backup in recovery journal")?;
        } else if let Some(summary) = indexed {
            // Cross-module moves have no inline backup. The destination may
            // now be the only usable copy, even if the index says otherwise.
            self.read_note(summary).context(
                "Cannot verify the original note. Move destination and journal retained for manual recovery",
            )?;
        }
        restore(&target, pending.old_note.as_deref())?;
        checkpoint("note restored")?;
        if pending.change_transcript {
            restore(
                &self.transcript_path(&pending.id),
                pending.old_transcript.as_deref(),
            )?;
            checkpoint("transcript restored")?;
        }
        files::remove(&path)?;
        checkpoint("journal removed")
    }

    pub(super) fn publish_delete(
        &self,
        mut index: LibraryIndex,
        deleted: NoteSummary,
    ) -> Result<LibraryIndex> {
        self.read_note(&deleted)?;
        files::present(&self.transcript_path(&deleted.id))?;
        let pending = PendingDelete {
            revision: uuid::Uuid::new_v4().to_string(),
            previous: index.revision.take(),
            deleted,
        };
        files::replace(
            &self.root.join("pending.json"),
            &serde_json::to_vec(&pending)?,
        )?;
        index.revision = Some(pending.revision);
        self.persist_index(&mut index)?;
        Ok(self.after_commit(index))
    }

    fn finish_delete(&self, index: &mut LibraryIndex, pending: PendingDelete) -> Result<()> {
        let n = pending.deleted;
        let journal = self.root.join("pending.json");
        ensure!(
            !n.id.is_empty()
                && !n.module_id.is_empty()
                && !pending.revision.is_empty()
                && pending.previous.as_ref() != Some(&pending.revision),
            "Invalid deletion journal"
        );
        if index.revision == pending.previous {
            ensure!(
                index
                    .notes
                    .iter()
                    .any(|s| s.id == n.id && s.module_id == n.module_id),
                "Missing original note during interrupted deletion"
            );
            return files::remove(&journal);
        }
        ensure!(
            index.revision.as_ref() == Some(&pending.revision)
                && !index.notes.iter().any(|s| slugify(&s.id) == slugify(&n.id)),
            "Index conflicts with deletion"
        );
        let cleanup = (|| -> Result<()> {
            self.sync_index()?;
            let path = self.note_path(&n.module_id, &n.id);
            if files::present(&path)? {
                self.read_note(&n)?;
            }
            checkpoint("delete note")?;
            files::remove(&path)?;
            checkpoint("delete transcript")?;
            files::remove(&self.transcript_path(&n.id))?;
            files::remove(&journal)
        })();
        if let Err(err) = cleanup {
            index.warning = Some(format!(
                "Removed from library. Deletion is pending on disk and will retry on next access. {err}"
            ));
        }
        Ok(())
    }

    fn finish_rename(&self, index: &mut LibraryIndex, pending: PendingRename) -> Result<()> {
        let journal = self.root.join("pending.json");
        let ids = index
            .notes
            .iter()
            .filter(|n| n.module_id == pending.module)
            .map(|n| &n.id);
        ensure!(
            !pending.revision.is_empty()
                && pending.previous.as_ref() != Some(&pending.revision)
                && !pending.originals.is_empty()
                && ids.eq(pending.originals.iter().map(|(id, _)| id)),
            "Index disagrees with interrupted module rename"
        );
        if index.revision.as_ref() == Some(&pending.revision) {
            if let Err(err) = self.sync_index().and_then(|_| files::remove(&journal)) {
                index.warning = Some(format!(
                    "Saved. Durability or cleanup needs attention: {err}"
                ));
            }
            return Ok(());
        }
        ensure!(
            index.revision == pending.previous,
            "Unexpected index revision during rename"
        );
        // Check the entire undo record before restoring any file.
        for (id, raw) in &pending.originals {
            Self::parse_note(raw, id).context("Invalid note backup in module rename")?;
        }
        for (id, raw) in &pending.originals {
            restore(&self.note_path(&pending.module, id), Some(raw))?;
            checkpoint("rename restored")?;
        }
        files::remove(&journal)
    }

    pub(super) fn publish_rename(
        &self,
        mut index: LibraryIndex,
        module: &str,
        new_name: &str,
    ) -> Result<LibraryIndex> {
        let Some(folder) = index.modules.iter_mut().find(|m| m.id == module) else {
            return Ok(index);
        };
        folder.name = new_name.to_owned();
        let mut pending = PendingRename {
            revision: uuid::Uuid::new_v4().to_string(),
            previous: index.revision.clone(),
            module: module.to_owned(),
            originals: Vec::new(),
        };
        files::directory(&self.root.join("notes"))?;
        let mut staged = Vec::new();
        for summary in index.notes.iter_mut().filter(|n| n.module_id == module) {
            let path = self.note_path(module, &summary.id);
            let raw = files::read(&path)?.context("Missing indexed note during rename")?;
            let mut note = Self::parse_note(&raw, &summary.id)?;
            note.module_name = new_name.to_owned();
            // Close staged descriptors so large modules don't exhaust the process limit.
            let temp = files::stage(&path, &serde_json::to_vec_pretty(&note)?)?.into_temp_path();
            staged.push((path, temp));
            pending.originals.push((summary.id.clone(), raw));
            summary.module_name = new_name.to_owned();
        }
        if staged.is_empty() {
            self.write_index(&mut index)?;
            return Ok(index);
        }
        index.revision = Some(pending.revision.clone());
        files::replace(
            &self.root.join("pending.json"),
            &serde_json::to_vec(&pending)?,
        )?;
        drop(pending);
        let publish = (|| -> Result<()> {
            for (path, temp) in staged {
                temp.persist(path)
                    .context("Could not publish renamed note")?;
                checkpoint("rename published")?;
            }
            // All of the renamed files share this directory.
            files::directory(&self.root.join("notes").join(slugify(module)))?.sync_all()?;
            self.persist_index(&mut index)
        })();
        if let Err(err) = publish {
            // Retry via the same recovery path on next access if rollback is interrupted.
            self.current()
                .with_context(|| format!("Rename failed ({err}). Rollback pending"))?;
            return Err(err);
        }
        Ok(self.after_commit(index))
    }

    pub(super) fn publish(
        &self,
        current: Option<LibraryIndex>,
        note: &StudyNote,
        transcript: Option<&str>,
        target_module: Option<&str>,
    ) -> Result<LibraryIndex> {
        ensure!(!note.id.is_empty(), "Missing note ID");
        let fresh = current.is_none();
        let previous = current.as_ref().and_then(|i| i.revision.clone());
        let mut index = current.unwrap_or_default();
        ensure!(
            !index
                .notes
                .iter()
                .any(|n| n.id != note.id && slugify(&n.id) == slugify(&note.id)),
            "Note filename collision"
        );
        let module = target_module.map(str::to_owned).unwrap_or_else(|| {
            ensure_module(&mut index, note.module_code.as_deref(), &note.module_name)
        });
        let folder = index
            .modules
            .iter()
            .find(|m| m.id == module)
            .context("Unknown module")?;
        let mut normalized;
        let note = if note.module_name != folder.name || note.module_code != folder.code {
            normalized = note.clone();
            normalized.module_name = folder.name.clone();
            normalized.module_code = folder.code.clone();
            &normalized
        } else {
            note
        };
        if let NoteSource::Panopto { session_id, .. } = &note.source
            && index.completed.remove(&format!("session:{session_id}"))
        {
            index.completed.insert(format!("unassigned:{session_id}"));
        }
        ensure!(!module.is_empty(), "Missing module ID");
        let source = index.notes.iter().find(|n| n.id == note.id);
        let source_path = source.map(|n| self.note_path(&n.module_id, &n.id));
        let target = self.note_path(&module, &note.id);
        files::directory(&self.root.join("notes"))?;
        files::private_dir(target.parent().unwrap())?;
        let old_note = files::read(&target)?;
        ensure!(
            old_note.is_some() == (source_path.as_ref() == Some(&target)),
            "Destination disagrees with the library index"
        );
        if let Some(raw) = &old_note {
            Self::parse_note(raw, &note.id).context("Cannot back up invalid indexed note")?;
        }
        let text = self.transcript_path(&note.id);
        let old_transcript = if transcript.is_some() {
            files::read(&text)?
        } else {
            None
        };
        ensure!(
            source.is_some() || old_transcript.is_none(),
            "Transcript already exists"
        );
        let pending = Pending {
            revision: uuid::Uuid::new_v4().to_string(),
            previous,
            fresh,
            id: note.id.clone(),
            module: module.clone(),
            source: source.map(|n| n.module_id.clone()),
            old_note,
            change_transcript: transcript.is_some(),
            old_transcript,
        };
        index.notes.retain(|n| n.id != note.id);
        index.notes.push(build_note_summary(note, &module));
        index.revision = Some(pending.revision.clone());
        files::replace(
            &self.root.join("pending.json"),
            &serde_json::to_vec(&pending)?,
        )?;
        checkpoint("journal published")?;
        files::replace(&target, &serde_json::to_vec_pretty(note)?)?;
        checkpoint("note published")?;
        if let Some(data) = transcript {
            files::replace(&text, data.as_bytes())?;
            checkpoint("transcript published")?;
        }
        self.persist_index(&mut index)?;
        Ok(self.after_commit(index))
    }

    // Once visible, never report a failed mutation or roll back a published index.
    fn after_commit(&self, mut index: LibraryIndex) -> LibraryIndex {
        if let Err(err) =
            checkpoint("index published").and_then(|_| self.finish_pending(Some(&mut index)))
        {
            index.warning = Some(format!(
                "Saved. Durability or cleanup needs attention: {err}"
            ));
        }
        index
    }
}

pub(super) fn checkpoint(_step: &str) -> Result<()> {
    #[cfg(test)]
    FAILURE.with(|failure| {
        if failure.get() == _step {
            if SKIP.get() > 0 {
                SKIP.set(SKIP.get() - 1);
                return Ok(());
            }
            failure.set("");
            anyhow::bail!("Interrupted at {_step}");
        }
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
thread_local! {
    static FAILURE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
    static SKIP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_rollback_keeps_destination_until_source_is_verified() {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        let mut note = sample_study_note();
        let before = store.save_note(&note, Some("original")).unwrap();
        let source = store.note_path(&before.notes[0].module_id, &note.id);
        let original = fs::read(&source).unwrap();
        let target = store.note_path("elsewhere", &note.id);
        let journal = dir.path().join("pending.json");
        note.module_name = "Elsewhere".into();
        note.module_code = None;
        FAILURE.set("index staged");
        assert!(store.save_note(&note, Some("new")).is_err());
        let moved = fs::read(&target).unwrap();
        let pending = fs::read(&journal).unwrap();
        let text = store.transcript_path(&note.id);
        let mut other = note.clone();
        other.id = "different".into();
        fs::remove_file(&source).unwrap();
        for damage in [
            None,
            Some(vec![b'{']),
            Some(serde_json::to_vec(&other).unwrap()),
        ] {
            if let Some(bytes) = damage {
                fs::write(&source, bytes).unwrap();
            }
            let reopened = Storage::at_root(dir.path().into()).unwrap();
            assert!(reopened.load_library().is_err());
            assert!(reopened.set_completed("note:other", true).is_err());
            assert_eq!(fs::read(&target).unwrap(), moved);
            assert_eq!(fs::read(&journal).unwrap(), pending);
            assert_eq!(fs::read_to_string(&text).unwrap(), "new");
        }
        fs::write(&source, original).unwrap();
        assert_eq!(store.load_library().unwrap(), before);
        assert_eq!(fs::read_to_string(text).unwrap(), "original");
        assert!(!target.exists() && !journal.exists());
    }

    fn rename_fixture(count: usize) -> (tempfile::TempDir, Storage, LibraryIndex) {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        let mut note = sample_study_note();
        note.id = "note-0".into();
        let mut index = store.save_note(&note, None).unwrap();
        let module = &index.modules[0].id;
        for i in 1..count {
            note.id = format!("note-{i}");
            fs::write(
                store.note_path(module, &note.id),
                serde_json::to_vec(&note).unwrap(),
            )
            .unwrap();
            index.notes.push(build_note_summary(&note, module));
        }
        store.write_index(&mut index).unwrap();
        (dir, store, index)
    }

    #[test]
    fn rename_preflights_every_note_before_replacing_any() {
        let (dir, store, index) = rename_fixture(2);
        let module = &index.modules[0].id;
        let first = store.note_path(module, "note-0");
        let second = store.note_path(module, "note-1");
        let original = fs::read(&first).unwrap();
        fs::remove_file(&second).unwrap();
        for damage in [None, Some(b"{".as_slice()), Some(original.as_slice())] {
            if let Some(bytes) = damage {
                fs::write(&second, bytes).unwrap();
            }
            assert!(store.rename_module(module, "Renamed").is_err());
            assert_eq!(fs::read(&first).unwrap(), original);
            assert!(!dir.path().join("pending.json").exists());
            assert_eq!(store.load_library().unwrap(), index);
        }
    }

    #[test]
    fn rename_failure_boundaries_preserve_consistency() {
        for count in [1, 50, 200] {
            check_rename_boundaries(count);
        }
    }

    fn check_rename_boundaries(count: usize) {
        let (dir, store, before) = rename_fixture(count);
        let module = &before.modules[0].id;
        let files = || {
            before
                .notes
                .iter()
                .map(|n| fs::read(store.note_path(module, &n.id)).unwrap())
                .collect::<Vec<_>>()
        };
        let original = files();
        let original_index = fs::read(store.library_path()).unwrap();
        for (step, skip) in [
            ("destination write", count / 2),
            ("rename published", 0),
            ("rename published", count / 2),
            ("rename published", count - 1),
            ("index staged", 0),
        ] {
            FAILURE.set(step);
            SKIP.set(skip);
            assert!(store.rename_module(module, "Renamed").is_err());
            assert_eq!(FAILURE.get(), "");
            assert_eq!(files(), original);
            assert_eq!(fs::read(store.library_path()).unwrap(), original_index);
            assert!(!dir.path().join("pending.json").exists());
        }
        FAILURE.set("index published");
        INDEX_READS.set(0);
        let committed = store.rename_module(module, "Renamed").unwrap();
        assert_eq!(INDEX_READS.get(), 1);
        assert!(committed.warning.is_some());
        let reopened = Storage::at_root(dir.path().into()).unwrap();
        let after = reopened.load_library().unwrap();
        assert_eq!(after.modules[0].name, "Renamed");
        assert_eq!(after.notes.len(), before.notes.len());
        for n in after.notes {
            assert_eq!(n.module_name, "Renamed");
            assert_eq!(reopened.read_note(&n).unwrap().module_name, "Renamed");
        }
        assert!(!dir.path().join("pending.json").exists());
    }

    #[test]
    fn interrupted_rename_validates_all_backups_and_resumes_rollback() {
        let (dir, store, before) = rename_fixture(2);
        let module = &before.modules[0].id;
        let journal = dir.path().join("pending.json");
        let mut pending = PendingRename {
            revision: "next".into(),
            previous: before.revision.clone(),
            module: module.clone(),
            originals: Vec::new(),
        };
        for n in &before.notes {
            let path = store.note_path(module, &n.id);
            pending
                .originals
                .push((n.id.clone(), fs::read_to_string(&path).unwrap()));
            let mut changed = store.read_note(n).unwrap();
            changed.module_name = "Renamed".into();
            fs::write(path, serde_json::to_vec(&changed).unwrap()).unwrap();
        }
        let valid = serde_json::to_vec(&pending).unwrap();
        pending.originals[1].1.clear();
        fs::write(&journal, serde_json::to_vec(&pending).unwrap()).unwrap();
        assert!(store.load_library().is_err());
        assert_eq!(
            store.read_note(&before.notes[0]).unwrap().module_name,
            "Renamed"
        );
        fs::write(&journal, valid).unwrap();
        FAILURE.set("rename restored");
        assert!(store.load_library().is_err());
        assert!(journal.exists());
        let reopened = Storage::at_root(dir.path().into()).unwrap();
        assert_eq!(reopened.load_library().unwrap(), before);
        for n in before.notes {
            assert_eq!(
                reopened.load_note(&n.id).unwrap().module_name,
                n.module_name
            );
        }
        assert!(!journal.exists());
    }

    #[test]
    fn incomplete_journal_cannot_remove_indexed_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        let note = sample_study_note();
        let index = store.save_note(&note, Some("original")).unwrap();
        let target = store.note_path(&index.notes[0].module_id, &note.id);
        let text = store.transcript_path(&note.id);
        let journal = dir.path().join("pending.json");
        let original = fs::read(&target).unwrap();
        FAILURE.set("journal published");
        assert!(store.save_note(&note, Some("new")).is_err());
        let valid: serde_json::Value =
            serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
        for field in [
            "previous",
            "source",
            "old_note",
            "old_transcript",
            "null_backup",
        ] {
            let mut damaged = valid.clone();
            if field == "null_backup" {
                damaged["old_note"] = serde_json::Value::Null;
            } else {
                damaged.as_object_mut().unwrap().remove(field).unwrap();
                assert!(serde_json::from_value::<Pending>(damaged.clone()).is_err());
            }
            let bytes = serde_json::to_vec(&damaged).unwrap();
            fs::write(&journal, &bytes).unwrap();
            assert!(store.load_library().is_err(), "{field}");
            assert_eq!(fs::read(&target).unwrap(), original);
            assert_eq!(fs::read_to_string(&text).unwrap(), "original");
            assert_eq!(fs::read(&journal).unwrap(), bytes);
        }
    }

    #[test]
    fn invalid_backups_leave_the_note_transcript_and_journal_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        let note = sample_study_note();
        let index = store.save_note(&note, Some("original")).unwrap();
        let target = store.note_path(&index.notes[0].module_id, &note.id);
        let text = store.transcript_path(&note.id);
        let journal = dir.path().join("pending.json");
        let original = fs::read(&target).unwrap();
        FAILURE.set("journal published");
        assert!(store.save_note(&note, Some("new")).is_err());
        let mut pending: Pending = serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
        let mut other = note.clone();
        other.id = "different-note".into();
        pending.old_transcript = Some("must not be restored".into());
        for backup in [String::new(), serde_json::to_string(&other).unwrap()] {
            pending.old_note = Some(backup);
            let bytes = serde_json::to_vec(&pending).unwrap();
            fs::write(&journal, &bytes).unwrap();
            assert!(store.load_library().is_err());
            assert_eq!(fs::read(&target).unwrap(), original);
            assert_eq!(fs::read_to_string(&text).unwrap(), "original");
            assert_eq!(fs::read(&journal).unwrap(), bytes);
        }
    }

    #[test]
    fn standalone_index_writes_distinguish_failed_commits_from_sync_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        let note = sample_study_note();
        let before = store.save_note(&note, Some("original")).unwrap();
        let module = &before.notes[0].module_id;
        let key = before.notes[0].completion_key();
        FAILURE.set("index staged");
        assert!(store.set_completed(&key, true).is_err());
        assert_eq!(store.load_library().unwrap(), before);

        let check_visible = |mut index: LibraryIndex| {
            assert!(index.warning.take().is_some());
            assert_eq!(store.load_library().unwrap(), index);
        };
        FAILURE.set("index directory sync");
        let progress = store.set_completed(&key, true).unwrap();
        assert!(progress.completed.contains(&key));
        check_visible(progress);

        FAILURE.set("index directory sync");
        let renamed = store.rename_module(module, "Renamed").unwrap();
        assert_eq!(renamed.modules[0].name, "Renamed");
        check_visible(renamed);

        fs::remove_file(store.library_path()).unwrap();
        FAILURE.set("index directory sync");
        let rebuilt = store.recover_library().unwrap();
        assert_eq!(rebuilt.notes[0].id, note.id);
        check_visible(rebuilt);

        FAILURE.set("index directory sync");
        let deleted = store.delete_note(&note.id).unwrap();
        assert!(deleted.notes.is_empty());
        assert!(deleted.warning.is_some());
        assert!(store.note_path(module, &note.id).is_file());
        assert_eq!(
            fs::read_to_string(store.transcript_path(&note.id)).unwrap(),
            "original"
        );
        check_visible(deleted);
        assert!(!store.transcript_path(&note.id).exists());
        assert!(!store.note_path(module, &note.id).exists());
    }

    #[test]
    fn deletion_is_restartable() {
        for step in ["index staged", "delete note", "delete transcript"] {
            let (_dir, store, index) = rename_fixture(1);
            let id = &index.notes[0].id;
            FAILURE.set(step);
            let deleted = store.delete_note(id);
            if step == "index staged" {
                assert!(deleted.is_err());
                assert!(store.load_note(id).is_ok());
            } else {
                assert!(deleted.unwrap().warning.is_some());
                assert!(store.recover_library().is_err());
                assert!(store.load_library().unwrap().notes.is_empty());
                assert!(store.note_files().unwrap().is_empty());
            }
        }
    }

    #[test]
    fn first_launch_survives_abandoned_staging_files() {
        for transcript in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let store = Storage::at_root(dir.path().into()).unwrap();
            let note = sample_study_note();
            FAILURE.set(if transcript {
                "note published"
            } else {
                "journal published"
            });
            assert!(store.ensure_sample_note_if_empty().is_err());
            let target = if transcript {
                store.transcript_path(&note.id)
            } else {
                store.note_path(&slugify(note.module_code.as_ref().unwrap()), &note.id)
            };
            // Leave the staged file on disk as a process exit without destructors would.
            let staged = files::stage(&target, b"partial").unwrap();
            drop(staged.keep().unwrap());
            drop(store);

            let store = Storage::at_root(dir.path().into()).unwrap();
            let index = store.ensure_sample_note_if_empty().unwrap();
            assert_eq!(index.notes.len(), 1);
            let (note, transcript) = store.load_note_with_transcript(&index.notes[0].id).unwrap();
            assert_eq!(note, sample_study_note());
            assert!(transcript.unwrap().starts_with("Built-in sample"));
            assert!(!dir.path().join("pending.json").exists());
        }
    }

    #[test]
    fn every_save_boundary_recovers_an_intact_pair() {
        for moving in [false, true] {
            for step in [
                "journal published",
                "destination write",
                "note published",
                "transcript published",
                "index staged",
                "index published",
                "index directory sync",
                "source removed",
                "journal removed",
            ] {
                if !moving && step == "source removed" {
                    continue;
                }
                let dir = tempfile::tempdir().unwrap();
                let store = Storage::at_root(dir.path().into()).unwrap();
                let old = sample_study_note();
                let before = store.save_note(&old, Some("before")).unwrap();
                let source = store.note_path(&before.notes[0].module_id, &old.id);
                let mut new = old.clone();
                new.title = "Replacement".into();
                if moving {
                    new.module_name = "Elsewhere".into();
                    new.module_code = None;
                }
                FAILURE.set(step);
                let result = store.save_note(&new, Some("after"));
                let committed = matches!(
                    step,
                    "index published"
                        | "index directory sync"
                        | "source removed"
                        | "journal removed"
                );
                if committed {
                    assert!(result.unwrap().warning.is_some(), "{step}");
                } else {
                    assert!(result.is_err(), "{step}");
                }
                assert_eq!(FAILURE.get(), "");
                let reopened = Storage::at_root(dir.path().into()).unwrap();
                let index = reopened.ensure_sample_note_if_empty().unwrap();
                if !committed {
                    assert_eq!(index, before);
                }
                let expected = if committed { &new } else { &old };
                assert_eq!(index.notes[0].title, expected.title);
                assert_eq!(&reopened.load_note(&old.id).unwrap(), expected);
                assert_eq!(
                    reopened.load_transcript(&old.id).unwrap(),
                    if committed { "after" } else { "before" }
                );
                assert_eq!(source.exists(), !moving || !committed);
                assert!(!dir.path().join("pending.json").exists());
            }
        }
    }

    #[test]
    fn rollback_can_itself_be_interrupted() {
        for step in ["note restored", "transcript restored"] {
            let dir = tempfile::tempdir().unwrap();
            let store = Storage::at_root(dir.path().into()).unwrap();
            let old = sample_study_note();
            store.save_note(&old, Some("original")).unwrap();
            // Exercise the pre-revision JSON format.
            let mut legacy = store.load_library().unwrap();
            legacy.revision = None;
            store.write_index(&mut legacy).unwrap();
            let mut changed = old.clone();
            changed.title = "changed".into();
            FAILURE.set("index staged");
            assert!(store.save_note(&changed, Some("changed")).is_err());
            FAILURE.set(step);
            assert!(store.load_library().is_err());
            let reopened = Storage::at_root(dir.path().into()).unwrap();
            assert_eq!(reopened.load_note(&old.id).unwrap(), old);
            assert_eq!(reopened.load_transcript(&old.id).unwrap(), "original");
        }
    }

    #[test]
    fn interrupted_first_save_leaves_no_orphan() {
        let dir = tempfile::tempdir().unwrap();
        let store = Storage::at_root(dir.path().into()).unwrap();
        FAILURE.set("transcript published");
        assert!(store.ensure_sample_note_if_empty().is_err());
        assert_eq!(store.ensure_sample_note_if_empty().unwrap().notes.len(), 1);
    }
}

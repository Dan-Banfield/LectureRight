//! Local-first XDG storage for LectureRight settings, 0600 Panopto session credentials,
//! module folders, StudyNote `.lrnote.json` files, cached transcripts, and quick-search index.

mod files;
mod transaction;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::agents::AgentKind;
use crate::generator::{DEFAULT_AGY_BINARY, DEFAULT_MODEL};
use crate::note::{NoteSource, StudyNote, sample_study_note};
use crate::panopto::{DEFAULT_PANOPTO_HOST, PanoptoSession};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StoredThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StoredRounding {
    Square,
    Subtle,
    Rounded,
    Round,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub theme_mode: StoredThemeMode,
    pub font_size: f32,
    pub rounding: StoredRounding,
    pub blur_enabled: bool,
    pub reduce_motion: bool,
    pub panopto_host: String,
    #[serde(default)]
    pub agent: AgentKind,
    #[serde(alias = "agy_binary")]
    pub agent_binary: String,
    #[serde(alias = "agy_model")]
    pub agent_model: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_mode: StoredThemeMode::Dark,
            font_size: 14.0,
            rounding: StoredRounding::Subtle,
            blur_enabled: true,
            reduce_motion: false,
            panopto_host: DEFAULT_PANOPTO_HOST.to_string(),
            agent: AgentKind::Antigravity,
            agent_binary: DEFAULT_AGY_BINARY.to_string(),
            agent_model: DEFAULT_MODEL.to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModuleFolder {
    pub id: String,
    pub code: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub module_id: String,
    pub module_code: Option<String>,
    pub module_name: String,
    pub lecture_date: Option<String>,
    pub duration_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panopto_host: Option<String>,
    pub panopto_session_id: Option<String>,
    pub generated_at: String,
    /// Indexed section headings & glossary terms for instant Ctrl+K Quick Switcher.
    #[serde(default)]
    pub section_headings: Vec<(String, String)>,
    #[serde(default)]
    pub glossary_terms: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LibraryIndex {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
    #[serde(skip)]
    pub warning: Option<String>,
    pub modules: Vec<ModuleFolder>,
    pub notes: Vec<NoteSummary>,
    #[serde(default)]
    pub completed: std::collections::BTreeSet<String>,
}

pub fn session_key(host: &str, session: &str) -> String {
    format!("panopto:{}:{session}", host.to_ascii_lowercase())
}

impl NoteSummary {
    pub fn completion_key(&self) -> String {
        match (&self.panopto_host, &self.panopto_session_id) {
            (Some(host), Some(id)) => session_key(host, id),
            _ => format!("note:{}", self.id),
        }
    }
}

impl LibraryIndex {
    pub fn find_note_by_session(&self, host: &str, session_id: &str) -> Option<&NoteSummary> {
        self.notes
            .iter()
            .filter(|n| {
                n.panopto_host
                    .as_ref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(host))
                    && n.panopto_session_id.as_deref() == Some(session_id)
            })
            .max_by(|a, b| a.generated_at.cmp(&b.generated_at).then(a.id.cmp(&b.id)))
    }

    pub fn notes_for_module(&self, module_id: &str) -> Vec<&NoteSummary> {
        let mut list: Vec<&NoteSummary> = self
            .notes
            .iter()
            .filter(|n| n.module_id == module_id)
            .collect();
        list.sort_by(|a, b| {
            b.lecture_date
                .cmp(&a.lecture_date)
                .then_with(|| b.generated_at.cmp(&a.generated_at))
        });
        list
    }
}

#[derive(Clone, Debug)]
pub struct Storage {
    root: PathBuf,
}

#[cfg(test)]
thread_local! {static INDEX_READS:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}

// A concurrent fork can hold a duplicate until exec. Release ownership
// explicitly rather than relying on the last descriptor being closed.
struct LibraryLock(fs::File);
impl Drop for LibraryLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Storage {
    pub fn default_xdg() -> Result<Self> {
        let base = dirs::data_dir()
            .or_else(dirs::home_dir)
            .context("Could not determine XDG data directory")?;
        Self::at_root(base.join("lectureright"))
    }

    pub fn at_root(root: PathBuf) -> Result<Self> {
        let root = std::path::absolute(root)?;
        fs::create_dir_all(root.parent().context("Missing storage parent")?)?;
        files::private_dir(&root)?;
        let store = Self { root };
        let _lock = store.lock()?;
        for name in ["notes", "transcripts"] {
            files::private_dir(&store.root.join(name))?;
        }
        // Only migrate known application data. Leave installer binaries and XDG parents alone.
        for name in [
            "settings.json",
            "session.json",
            "pending.json",
            "session.revoked",
        ] {
            files::protect(&store.root.join(name))?;
        }
        for entry in fs::read_dir(&store.root)? {
            let path = entry?.path();
            if path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("library.damaged-")
            {
                files::protect(&path)?;
            }
        }
        for path in store.note_files()? {
            files::protect(&path)?;
        }
        for entry in fs::read_dir(store.root.join("transcripts"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|s| s == "txt") {
                files::protect(&path)?;
            }
        }
        Ok(store)
    }

    fn note_files(&self) -> Result<Vec<PathBuf>> {
        files::directory(&self.root.join("notes"))?;
        let mut paths = Vec::new();
        for entry in fs::read_dir(self.root.join("notes"))? {
            let entry = entry?;
            anyhow::ensure!(
                !entry.file_type()?.is_symlink(),
                "Unexpected link in notes directory"
            );
            if !entry.file_type()?.is_dir() {
                continue;
            }
            files::private_dir(&entry.path())?;
            for file in fs::read_dir(entry.path())? {
                let file = file?;
                if file.file_name().to_string_lossy().ends_with(".lrnote.json") {
                    paths.push(file.path());
                }
            }
        }
        paths.sort();
        Ok(paths)
    }

    // The directory inode survives every index replacement. Never wait on the UI thread.
    fn lock(&self) -> Result<LibraryLock> {
        let dir = files::directory(&self.root)?;
        dir.try_lock()
            .context("Library is busy in another operation. Try again.")?;
        Ok(LibraryLock(dir))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    fn session_path(&self) -> PathBuf {
        self.root.join("session.json")
    }

    fn library_path(&self) -> PathBuf {
        self.root.join("library.json")
    }

    fn note_path(&self, module_id: &str, note_id: &str) -> PathBuf {
        self.root
            .join("notes")
            .join(slugify(module_id))
            .join(format!("{}.lrnote.json", slugify(note_id)))
    }

    fn transcript_path(&self, note_id: &str) -> PathBuf {
        self.root
            .join("transcripts")
            .join(format!("{}.txt", slugify(note_id)))
    }

    pub fn load_settings(&self) -> AppSettings {
        files::read(&self.settings_path())
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        files::replace(&self.settings_path(), &serde_json::to_vec_pretty(settings)?)
    }

    fn revoked_path(&self) -> PathBuf {
        self.root.join("session.revoked")
    }

    pub fn load_session(&self) -> Option<PanoptoSession> {
        if files::present(&self.revoked_path()).ok()? {
            return None;
        }
        files::read(&self.session_path())
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_session(&self, session: &PanoptoSession) -> Result<()> {
        // If replacement fails, do not authenticate a different account on restart.
        files::replace(&self.revoked_path(), b"")?;
        files::replace(&self.session_path(), &serde_json::to_vec_pretty(session)?)?;
        files::remove(&self.revoked_path())
    }

    pub fn clear_session(&self) -> Result<()> {
        files::replace(&self.revoked_path(), b"")?;
        files::remove(&self.session_path())?;
        files::remove(&self.revoked_path())
    }

    fn read_index(&self) -> Result<Option<LibraryIndex>> {
        #[cfg(test)]
        INDEX_READS.set(INDEX_READS.get() + 1);
        files::protect(&self.library_path()).context("Library index inaccessible")?;
        let Some(raw) = files::read(&self.library_path()).context("Library index unreadable")?
        else {
            return Ok(None);
        };
        let mut index: LibraryIndex =
            serde_json::from_str(&raw).context("Damaged or unsupported library index")?;
        let modules: HashSet<_> = index.modules.iter().map(|m| &m.id).collect();
        let mut ids = HashSet::new();
        for note in &index.notes {
            anyhow::ensure!(
                !note.id.is_empty()
                    && ids.insert(slugify(&note.id))
                    && modules.contains(&note.module_id),
                "Invalid or ambiguous note entry in library index"
            );
        }
        index.modules.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Some(index))
    }

    fn current(&self) -> Result<Option<LibraryIndex>> {
        let mut index = self.read_index()?;
        self.finish_pending(index.as_mut())?;
        // Only inspect legacy sources after recovery has restored the committed files.
        if let Some(index) = &mut index {
            for summary in &mut index.notes {
                if summary.panopto_host.is_none()
                    && summary.panopto_session_id.is_some()
                    && let Ok(StudyNote {
                        source:
                            NoteSource::Panopto {
                                host, session_id, ..
                            },
                        ..
                    }) = self.read_note(summary)
                    && summary.panopto_session_id.as_ref() == Some(&session_id)
                {
                    summary.panopto_host = crate::panopto::canonical_host(&host).ok();
                }
            }
            // Never let an ambiguous key acquire a tenant later as a side effect
            // of deleting a duplicate or downloading an unrelated recording.
            let legacy: Vec<_> = index
                .completed
                .iter()
                .filter_map(|k| k.strip_prefix("session:").map(str::to_owned))
                .collect();
            for id in legacy {
                let hosts: HashSet<_> = index
                    .notes
                    .iter()
                    .filter(|n| n.panopto_session_id.as_ref() == Some(&id))
                    .map(|n| n.panopto_host.as_deref())
                    .collect();
                if hosts.len() == 1
                    && let Some(Some(host)) = hosts.iter().next()
                {
                    index.completed.remove(&format!("session:{id}"));
                    index.completed.insert(session_key(host, &id));
                } else if !hosts.is_empty() {
                    index.completed.remove(&format!("session:{id}"));
                    index.completed.insert(format!("unassigned:{id}"));
                }
            }
            let mut ids = HashSet::new();
            if index.modules.iter().any(|m| !ids.insert(slugify(&m.id))) {
                index.warning = Some(
                    "Duplicate module IDs. Run lectureright --repair-modules to separate folders by their saved names and codes.".into(),
                );
            }
        }
        if index.is_none() {
            let notes = self.root.join("notes");
            let transcripts = self.root.join("transcripts");
            files::directory(&notes)?;
            files::directory(&transcripts)?;
            anyhow::ensure!(
                files::contains_only_staging(&transcripts)?,
                "Missing index with existing library data"
            );
            for entry in fs::read_dir(notes)? {
                let entry = entry?;
                anyhow::ensure!(
                    entry.file_type()?.is_dir() && files::contains_only_staging(&entry.path())?,
                    "Missing index with existing library data"
                );
            }
        }
        Ok(index)
    }

    // A pending committed cleanup may be retried on reads. Keep the journal
    // until it succeeds, so a subsequent mutation cannot overwrite it.
    fn writable(&self) -> Result<Option<LibraryIndex>> {
        let index = self.current()?;
        if let Some(warning) = index.as_ref().and_then(|i| i.warning.as_ref()) {
            anyhow::bail!("Writes paused. {warning}");
        }
        Ok(index)
    }

    pub fn load_library(&self) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        self.current()?.context("Library has not been initialised")
    }

    pub fn set_completed(&self, key: &str, completed: bool) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        let mut index = self.writable()?.context("Missing library index")?;
        let changed = if completed {
            index.completed.insert(key.to_owned())
        } else {
            index.completed.remove(key)
        };
        if changed {
            self.write_index(&mut index)?;
        }
        Ok(index)
    }

    // The rename is the commit point. Callers must sync the directory before cleanup.
    fn persist_index(&self, index: &mut LibraryIndex) -> Result<()> {
        index.modules.sort_by(|a, b| a.name.cmp(&b.name));
        let path = self.library_path();
        let staged = files::stage(&path, &serde_json::to_vec_pretty(index)?)?;
        transaction::checkpoint("index staged")?;
        staged
            .persist(path)
            .context("Could not publish library index")?;
        Ok(())
    }

    fn sync_index(&self) -> Result<()> {
        transaction::checkpoint("index directory sync")?;
        files::directory(&self.root)?.sync_all()?;
        Ok(())
    }

    fn write_index(&self, index: &mut LibraryIndex) -> Result<()> {
        self.persist_index(index)?;
        if let Err(err) = self.sync_index() {
            index.warning = Some(format!(
                "The library was updated, but the change may be lost after a crash. {err}"
            ));
        }
        Ok(())
    }

    /// A valid empty index records an intentional empty library. Only seed a fresh store.
    pub fn ensure_sample_note_if_empty(&self) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        if let Some(index) = self.current()? {
            return Ok(index);
        }
        self.publish(None, &sample_study_note(), Some(SAMPLE_TRANSCRIPT), None)
    }

    pub fn save_note(&self, note: &StudyNote, transcript: Option<&str>) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        self.publish(self.writable()?, note, transcript, None)
    }

    fn read_note(&self, summary: &NoteSummary) -> Result<StudyNote> {
        files::directory(&self.root.join("notes"))?;
        let path = self.note_path(&summary.module_id, &summary.id);
        let raw = files::read(&path)?.context("Missing indexed note")?;
        Self::parse_note(&raw, &summary.id)
    }

    fn parse_note(raw: &str, expected_id: &str) -> Result<StudyNote> {
        let note: StudyNote = serde_json::from_str(raw)?;
        anyhow::ensure!(note.id == expected_id, "Unexpected note ID");
        Ok(note)
    }

    pub fn load_note(&self, note_id: &str) -> Result<StudyNote> {
        let _lock = self.lock()?;
        let index = self.current()?.context("Missing library index")?;
        self.read_note(
            index
                .notes
                .iter()
                .find(|n| n.id == note_id)
                .context("Note not found")?,
        )
    }

    pub fn load_note_with_transcript(&self, note_id: &str) -> Result<(StudyNote, Option<String>)> {
        let _lock = self.lock()?;
        let index = self.current()?.context("Missing library index")?;
        let summary = index
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .context("Note not found")?;
        let note = self.read_note(summary)?;
        let transcript = files::read(&self.transcript_path(note_id))
            .context("Could not read cached transcript")?;
        Ok((note, transcript))
    }

    pub fn load_transcript(&self, note_id: &str) -> Option<String> {
        let _lock = self.lock().ok()?;
        let index = self.current().ok()??;
        index.notes.iter().find(|n| n.id == note_id)?;
        files::read(&self.transcript_path(note_id)).ok()?
    }

    /// Explicit, offline recovery only. Never guess between conflicting copies.
    pub fn recover_library(&self) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        anyhow::ensure!(
            !files::present(&self.root.join("pending.json"))?,
            "Pending save needs manual inspection"
        );
        anyhow::ensure!(
            !matches!(self.read_index(), Ok(Some(_))),
            "Library index is already valid"
        );
        let mut index = LibraryIndex::default();
        let mut ids = HashSet::new();
        for path in self.note_files()? {
            let note: StudyNote =
                serde_json::from_str(&files::read(&path)?.context("Missing note")?)?;
            let module = path
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_str()
                .context("Invalid module path")?;
            anyhow::ensure!(
                path == self.note_path(module, &note.id)
                    && !note.id.is_empty()
                    && ids.insert(slugify(&note.id)),
                "Ambiguous note files"
            );
            if !index.modules.iter().any(|m| m.id == module) {
                index.modules.push(ModuleFolder {
                    id: module.into(),
                    name: note.module_name.clone(),
                    code: note.module_code.clone(),
                });
            }
            index.notes.push(build_note_summary(&note, module));
        }
        anyhow::ensure!(!index.notes.is_empty(), "No notes found to recover");
        if files::present(&self.library_path())? {
            let bytes = files::read_bytes(&self.library_path())?.context("Index disappeared")?;
            files::replace(
                &self
                    .root
                    .join(format!("library.damaged-{}", uuid::Uuid::new_v4())),
                &bytes,
            )?;
        }
        self.write_index(&mut index)?;
        Ok(index)
    }

    pub fn delete_note(&self, note_id: &str) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        let mut index = self.writable()?.context("Missing library index")?;
        let pos = index
            .notes
            .iter()
            .position(|n| n.id == note_id)
            .context("Note no longer exists")?;
        let removed = index.notes.remove(pos);
        if removed.panopto_session_id.is_none() {
            index.completed.remove(&removed.completion_key());
        }
        if !index.notes.iter().any(|n| n.module_id == removed.module_id) {
            index.modules.retain(|m| m.id != removed.module_id);
        }
        self.publish_delete(index, removed)
    }

    pub fn move_to_existing(&self, id: &str, module_id: &str) -> Result<(StudyNote, LibraryIndex)> {
        let _lock = self.lock()?;
        let index = self.writable()?.context("Missing library index")?;
        let module = index
            .modules
            .iter()
            .find(|m| m.id == module_id)
            .context("Folder no longer exists")?;
        let mut note = self.read_note(
            index
                .notes
                .iter()
                .find(|n| n.id == id)
                .context("Note not found")?,
        )?;
        note.module_name = module.name.clone();
        note.module_code = module.code.clone();
        let index = self.publish(Some(index), &note, None, Some(module_id))?;
        Ok((note, index))
    }

    // A repair commits one move at a time. On interruption, the remaining
    // duplicate folders stay visible and the command can be run again.
    pub fn repair_modules(&self) -> Result<LibraryIndex> {
        let _lock = self.lock()?;
        let mut index = self.current()?.context("No library")?;
        anyhow::ensure!(
            !files::present(&self.root.join("pending.json"))?,
            "Pending cleanup"
        );
        while let Some(pos) = index.modules.iter().enumerate().position(|(i, m)| {
            index.modules[..i]
                .iter()
                .any(|other| slugify(&other.id) == slugify(&m.id))
        }) {
            let folder = index.modules[pos].clone();
            let shared = index.modules.iter().filter(|m| m.id == folder.id).count() > 1;
            let matches = |n: &NoteSummary| {
                n.module_id == folder.id
                    && (!shared || (n.module_name == folder.name && n.module_code == folder.code))
            };
            let affected: Vec<_> = index.notes.iter().filter(|n| matches(n)).cloned().collect();
            let new_id = unused_id(&index, &folder.id);
            index.modules.push(ModuleFolder {
                id: new_id.clone(),
                ..folder.clone()
            });
            for summary in affected {
                let note = self.read_note(&summary)?;
                anyhow::ensure!(
                    note.module_code == summary.module_code
                        && note.module_name == summary.module_name,
                    "Inconsistent module metadata"
                );
                index.warning = None;
                index = self.publish(Some(index), &note, None, Some(&new_id))?;
                anyhow::ensure!(index.warning.is_none(), "Repair paused for cleanup");
                // Publishing sorts the folders. Remove only the original duplicate after all moves.
            }
            let old = index
                .modules
                .iter()
                .position(|m| m == &folder)
                .context("Original folder disappeared during repair")?;
            index.modules.remove(old);
            index.warning = None;
            self.write_index(&mut index)?;
            if index.warning.is_some() {
                break;
            }
        }
        Ok(index)
    }

    /// Check the exact selected summary under the same lock as publication.
    pub fn save_generated(
        &self,
        mut note: StudyNote,
        text: &str,
        expected: Option<&NoteSummary>,
    ) -> Result<(StudyNote, LibraryIndex)> {
        let _lock = self.lock()?;
        let index = self.writable()?.context("Missing library index")?;
        if let Some(old) = expected {
            anyhow::ensure!(
                index.notes.iter().any(|n| n == old),
                "This note was moved, changed or deleted during generation. Reopen it and try again."
            );
            let previous = self.read_note(old)?;
            note.id = previous.id;
            note.source = previous.source;
            note.module_code = previous.module_code;
            note.module_name = previous.module_name;
        } else if let NoteSource::Panopto {
            host, session_id, ..
        } = &note.source
        {
            anyhow::ensure!(
                index.find_note_by_session(host, session_id).is_none(),
                "Notes for this lecture were saved in another window."
            );
        }
        let result = self.publish(
            Some(index),
            &note,
            Some(text),
            expected.map(|n| n.module_id.as_str()),
        )?;
        let saved = result.notes.last().context("Missing generated summary")?;
        note.module_code = saved.module_code.clone();
        note.module_name = saved.module_name.clone();
        Ok((note, result))
    }

    pub fn move_note_to_module(
        &self,
        note_id: &str,
        target_module_name: &str,
        target_module_code: Option<String>,
    ) -> Result<(StudyNote, LibraryIndex)> {
        let _lock = self.lock()?;
        let index = self.writable()?.context("Missing library index")?;
        let mut note = self.read_note(
            index
                .notes
                .iter()
                .find(|n| n.id == note_id)
                .context("Note not found")?,
        )?;
        note.module_name = target_module_name.trim().to_string();
        note.module_code = target_module_code;
        let index = self.publish(Some(index), &note, None, None)?;
        let saved = index.notes.last().context("Missing moved summary")?;
        note.module_code = saved.module_code.clone();
        note.module_name = saved.module_name.clone();
        Ok((note, index))
    }

    pub fn rename_module(&self, module_id: &str, new_name: &str) -> Result<LibraryIndex> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return self.load_library();
        }
        let _lock = self.lock()?;
        let index = self.writable()?.context("Missing library index")?;
        anyhow::ensure!(
            index.modules.iter().any(|m| m.id == module_id),
            "Folder no longer exists"
        );
        self.publish_rename(index, module_id, new_name)
    }
}

pub const SAMPLE_TRANSCRIPT: &str =
    "Built-in sample lecture note showcasing LectureRight's custom GPUI renderer.";

fn unused_id(index: &LibraryIndex, name: &str) -> String {
    let base = slugify(name);
    let mut id = base.clone();
    let mut i = 2;
    while index.modules.iter().any(|m| slugify(&m.id) == id) {
        id = format!("{base}-{i}");
        i += 1;
    }
    id
}

fn ensure_module(index: &mut LibraryIndex, code: Option<&str>, name: &str) -> String {
    let clean_name = if name.trim().is_empty() {
        "General"
    } else {
        name.trim()
    };
    if let Some(code) = code
        && let Some(existing) = index
            .modules
            .iter()
            .find(|m| m.code.as_deref().map(|c| c.eq_ignore_ascii_case(code)) == Some(true))
    {
        return existing.id.clone();
    }
    if let Some(existing) = index
        .modules
        .iter()
        .find(|m| code.is_none() && m.code.is_none() && m.name.eq_ignore_ascii_case(clean_name))
    {
        return existing.id.clone();
    }
    let id = unused_id(index, code.unwrap_or(clean_name));
    index.modules.push(ModuleFolder {
        id: id.clone(),
        code: code.map(ToString::to_string),
        name: clean_name.to_string(),
    });
    id
}

fn build_note_summary(note: &StudyNote, module_id: &str) -> NoteSummary {
    let panopto_session_id = match &note.source {
        NoteSource::Panopto { session_id, .. } => Some(session_id.clone()),
        _ => None,
    };
    NoteSummary {
        id: note.id.clone(),
        title: note.title.clone(),
        module_id: module_id.to_string(),
        module_code: note.module_code.clone(),
        module_name: note.module_name.clone(),
        lecture_date: note.lecture_date.clone(),
        duration_minutes: note.duration_minutes,
        panopto_host: match &note.source {
            NoteSource::Panopto { host, .. } => crate::panopto::canonical_host(host).ok(),
            _ => None,
        },
        panopto_session_id,
        generated_at: note.generated_at.clone(),
        section_headings: note
            .sections
            .iter()
            .map(|s| (s.id.clone(), s.heading.clone()))
            .collect(),
        glossary_terms: note.glossary.iter().map(|g| g.term.clone()).collect(),
    }
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "general".to_string()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_releases_even_while_a_duplicate_descriptor_is_alive() {
        let root = tempfile::tempdir().unwrap();
        let storage = Storage::at_root(root.path().into()).unwrap();
        let guard = storage.lock().unwrap();
        let _duplicate = guard.0.try_clone().unwrap();
        assert!(storage.lock().is_err());
        drop(guard);
        assert!(storage.lock().is_ok());
    }

    #[test]
    fn completion_survives_library_updates_and_can_be_cleared() {
        let dir = std::env::temp_dir().join(format!("lr-test-{}", uuid::Uuid::new_v4()));
        let store = Storage::at_root(dir.clone()).unwrap();
        let index: LibraryIndex = serde_json::from_str(r#"{"modules":[],"notes":[]}"#).unwrap();
        assert!(index.completed.is_empty());
        store.ensure_sample_note_if_empty().unwrap();
        store.set_completed("session:123", true).unwrap();
        let index = store.ensure_sample_note_if_empty().unwrap();
        assert!(index.completed.contains("session:123"));
        store.set_completed("session:123", false).unwrap();
        assert!(store.load_library().unwrap().completed.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn storage_roundtrip_and_0600_session_permissions() {
        let dir = std::env::temp_dir().join(format!("lr-test-{}", uuid::Uuid::new_v4()));
        let store = Storage::at_root(dir.clone()).unwrap();

        let sess = PanoptoSession::from_cookie_header(
            "recap.cloud.panopto.eu",
            ".ASPXAUTH=secret_val; csrfToken=abc",
        );
        store.save_session(&sess).unwrap();
        let loaded_sess = store.load_session().unwrap();
        assert_eq!(loaded_sess.host, "recap.cloud.panopto.eu");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("session.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let idx = store.ensure_sample_note_if_empty().unwrap();
        assert_eq!(idx.notes.len(), 1);
        assert_eq!(idx.modules.len(), 1);
        let note_id = idx.notes[0].id.clone();
        let note = store.load_note(&note_id).unwrap();
        assert_eq!(note.module_code.as_deref(), Some("CSC2032"));

        let (moved, idx2) = store
            .move_note_to_module(&note_id, "CSC2031 — Security", Some("CSC2031".into()))
            .unwrap();
        assert_eq!(moved.module_code.as_deref(), Some("CSC2031"));
        assert!(
            idx2.modules
                .iter()
                .any(|m| m.code.as_deref() == Some("CSC2031"))
        );

        let _ = fs::remove_dir_all(dir);
    }
}

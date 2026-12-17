//! Local-first XDG storage for LectureRight settings, 0600 Panopto session credentials,
//! module folders, StudyNote `.lrnote.json` files, cached transcripts, and quick-search index.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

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
    pub agy_binary: String,
    pub agy_model: String,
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
            agy_binary: DEFAULT_AGY_BINARY.to_string(),
            agy_model: DEFAULT_MODEL.to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModuleFolder {
    pub id: String,
    pub code: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub module_id: String,
    pub module_code: Option<String>,
    pub module_name: String,
    pub lecture_date: Option<String>,
    pub duration_minutes: Option<u32>,
    pub panopto_session_id: Option<String>,
    pub generated_at: String,
    /// Indexed section headings & glossary terms for instant Ctrl+K Quick Switcher.
    #[serde(default)]
    pub section_headings: Vec<(String, String)>,
    #[serde(default)]
    pub glossary_terms: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibraryIndex {
    pub modules: Vec<ModuleFolder>,
    pub notes: Vec<NoteSummary>,
    #[serde(default)]
    pub completed: std::collections::BTreeSet<String>,
}

impl NoteSummary {
    pub fn completion_key(&self) -> String {
        match &self.panopto_session_id {
            Some(id) => format!("session:{id}"),
            None => format!("note:{}", self.id),
        }
    }
}

impl LibraryIndex {
    pub fn toggle_completed(&mut self, key: &str) {
        if !self.completed.remove(key) {
            self.completed.insert(key.to_owned());
        }
    }

    pub fn find_note_by_session(&self, session_id: &str) -> Option<&NoteSummary> {
        self.notes
            .iter()
            .find(|n| n.panopto_session_id.as_deref() == Some(session_id))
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

impl Storage {
    pub fn default_xdg() -> Result<Self> {
        let base = dirs::data_dir()
            .or_else(dirs::home_dir)
            .context("Could not determine XDG data directory")?;
        Self::at_root(base.join("lectureright"))
    }

    pub fn at_root(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("notes"))?;
        fs::create_dir_all(root.join("transcripts"))?;
        Ok(Self { root })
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
        fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string_pretty(settings)?;
        fs::write(self.settings_path(), json)?;
        Ok(())
    }

    pub fn load_session(&self) -> Option<PanoptoSession> {
        fs::read_to_string(self.session_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_session(&self, session: &PanoptoSession) -> Result<()> {
        let path = self.session_path();
        let json = serde_json::to_string_pretty(session)?;
        fs::write(&path, json)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(&path, perms)?;
        }
        Ok(())
    }

    pub fn clear_session(&self) -> Result<()> {
        let path = self.session_path();
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn load_library(&self) -> LibraryIndex {
        let mut idx: LibraryIndex = fs::read_to_string(self.library_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        idx.modules.sort_by(|a, b| a.name.cmp(&b.name));
        idx
    }

    pub fn save_library(&self, index: &LibraryIndex) -> Result<()> {
        let mut sorted = index.clone();
        sorted.modules.sort_by(|a, b| a.name.cmp(&b.name));
        let json = serde_json::to_string_pretty(&sorted)?;
        fs::write(self.library_path(), json)?;
        Ok(())
    }

    /// Seed the rich built-in sample note on first clean launch so the user can preview the reader.
    pub fn ensure_sample_note_if_empty(&self) -> Result<LibraryIndex> {
        let index = self.load_library();
        if !index.notes.is_empty() {
            return Ok(index);
        }
        let sample = sample_study_note();
        self.save_note(&sample, Some("Built-in sample lecture note showcasing LectureRight's custom GPUI renderer."))
    }

    pub fn save_note(
        &self,
        note: &StudyNote,
        transcript: Option<&str>,
    ) -> Result<LibraryIndex> {
        let mut index = self.load_library();
        let module_id = ensure_module(&mut index, note.module_code.as_deref(), &note.module_name);

        // Remove old file if moving/updating existing note.
        if let Some(existing) = index.notes.iter().find(|n| n.id == note.id) {
            if existing.module_id != module_id {
                let old_path = self.note_path(&existing.module_id, &existing.id);
                let _ = fs::remove_file(old_path);
            }
        }

        let note_file = self.note_path(&module_id, &note.id);
        if let Some(parent) = note_file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&note_file, serde_json::to_string_pretty(note)?)?;

        if let Some(tr) = transcript {
            fs::write(self.transcript_path(&note.id), tr)?;
        }

        let summary = build_note_summary(note, &module_id);
        index.notes.retain(|n| n.id != note.id);
        index.notes.push(summary);
        self.save_library(&index)?;
        Ok(index)
    }

    pub fn load_note(&self, note_id: &str) -> Result<StudyNote> {
        let index = self.load_library();
        let summary = index
            .notes
            .iter()
            .find(|n| n.id == note_id)
            .with_context(|| format!("Note {note_id} not found in library"))?;
        let path = self.note_path(&summary.module_id, note_id);
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("Failed reading note file {}", path.display()))?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn load_transcript(&self, note_id: &str) -> Option<String> {
        fs::read_to_string(self.transcript_path(note_id)).ok()
    }

    pub fn delete_note(&self, note_id: &str) -> Result<LibraryIndex> {
        let mut index = self.load_library();
        if let Some(pos) = index.notes.iter().position(|n| n.id == note_id) {
            let removed = index.notes.remove(pos);
            if removed.panopto_session_id.is_none() {
                index.completed.remove(&removed.completion_key());
            }
            let _ = fs::remove_file(self.note_path(&removed.module_id, note_id));
            let _ = fs::remove_file(self.transcript_path(note_id));
            // Keep module folders only if they still have notes.
            let used: BTreeMap<String, usize> =
                index.notes.iter().fold(BTreeMap::new(), |mut acc, n| {
                    *acc.entry(n.module_id.clone()).or_default() += 1;
                    acc
                });
            index.modules.retain(|m| used.contains_key(&m.id));
            self.save_library(&index)?;
        }
        Ok(index)
    }

    pub fn move_note_to_module(
        &self,
        note_id: &str,
        target_module_name: &str,
        target_module_code: Option<String>,
    ) -> Result<(StudyNote, LibraryIndex)> {
        let mut note = self.load_note(note_id)?;
        note.module_name = target_module_name.trim().to_string();
        note.module_code = target_module_code;
        let index = self.save_note(&note, None)?;
        Ok((note, index))
    }

    pub fn rename_module(&self, module_id: &str, new_name: &str) -> Result<LibraryIndex> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Ok(self.load_library());
        }
        let mut index = self.load_library();
        if let Some(m) = index.modules.iter_mut().find(|m| m.id == module_id) {
            m.name = new_name.to_string();
        }
        let matching_ids: Vec<String> = index
            .notes
            .iter()
            .filter(|n| n.module_id == module_id)
            .map(|n| n.id.clone())
            .collect();
        for note_id in matching_ids {
            if let Ok(mut note) = self.load_note(&note_id) {
                note.module_name = new_name.to_string();
                let path = self.note_path(module_id, &note_id);
                let _ = fs::write(path, serde_json::to_string_pretty(&note)?);
            }
        }
        for summary in index.notes.iter_mut().filter(|n| n.module_id == module_id) {
            summary.module_name = new_name.to_string();
        }
        self.save_library(&index)?;
        Ok(index)
    }
}

fn ensure_module(index: &mut LibraryIndex, code: Option<&str>, name: &str) -> String {
    let clean_name = if name.trim().is_empty() {
        "General"
    } else {
        name.trim()
    };
    if let Some(code) = code {
        if let Some(existing) = index
            .modules
            .iter()
            .find(|m| m.code.as_deref().map(|c| c.eq_ignore_ascii_case(code)) == Some(true))
        {
            return existing.id.clone();
        }
    }
    if let Some(existing) = index
        .modules
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(clean_name))
    {
        return existing.id.clone();
    }
    let id = slugify(code.unwrap_or(clean_name));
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
    fn completion_survives_library_updates_and_can_be_cleared() {
        let dir = std::env::temp_dir().join(format!("lr-test-{}", uuid::Uuid::new_v4()));
        let store = Storage::at_root(dir.clone()).unwrap();
        let mut index: LibraryIndex = serde_json::from_str(r#"{"modules":[],"notes":[]}"#).unwrap();
        assert!(index.completed.is_empty());
        index.toggle_completed("session:123");
        store.save_library(&index).unwrap();
        let mut index = store.ensure_sample_note_if_empty().unwrap();
        assert!(index.completed.contains("session:123"));
        index.toggle_completed("session:123");
        store.save_library(&index).unwrap();
        assert!(store.load_library().completed.is_empty());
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
        assert!(idx2.modules.iter().any(|m| m.code.as_deref() == Some("CSC2031")));

        let _ = fs::remove_dir_all(dir);
    }
}

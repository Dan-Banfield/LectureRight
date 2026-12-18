mod auth;
mod generation;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Stdio;

use std::time::Duration;

use gpui::Context;
use lectureright_core::generator::{GenerationRequest, generate_with_agent};
use lectureright_core::note::{NoteSource, StudyNote};
use lectureright_core::panopto::{
    PanoptoClient, PanoptoSession, RecapFolder, RecapLecture, canonical_host, normalize_module_name,
};
use lectureright_core::storage::{
    AppSettings, LibraryIndex, Storage, StoredRounding, StoredThemeMode,
};
use lectureright_core::transcription;
use serde::Deserialize;
use tokio::process::Command;
use tokio::sync::oneshot;
use ui::{Rounding, Theme, ThemeMode};

use crate::runtime::spawn_tokio;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    RecapBrowser,
    NoteReader(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthStatus {
    SignedOut,
    SigningIn,
    SignedIn { host: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LectureSort {
    Newest,
    Title,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastItem {
    pub id: String,
    pub strong: String,
    pub detail: Option<String>,
    pub kind: ToastKind,
    pub progress: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    PasteCookie,
    ConfirmHost(String),
    Delete(String),
    Folders,
    QuickSwitcher,
    TranscriptViewer,
    MoveModule(String),
    RenameModule(String),
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationStage {
    PreparingModels,
    DownloadingAudio,
    Transcribing,
    GeneratingNotes,
    Saving,
}

impl GenerationStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::PreparingModels => "Preparing Whisper models…",
            Self::DownloadingAudio => "Downloading lecture audio…",
            Self::Transcribing => "Transcribing locally with Small.en…",
            Self::GeneratingNotes => "Generating study notes…",
            Self::Saving => "Filing into module folder…",
        }
    }

    pub fn progress(self) -> f32 {
        match self {
            Self::PreparingModels => 0.08,
            Self::DownloadingAudio => 0.20,
            Self::Transcribing => 0.40,
            Self::GeneratingNotes => 0.65,
            Self::Saving => 0.92,
        }
    }
}

pub struct GenerationJob {
    pub job_id: String,
    pub session_id: Option<String>,
    pub title: String,
    pub module_name: String,
    pub stage: GenerationStage,
    account: Option<u64>,
    cancel_tx: oneshot::Sender<()>,
}

#[derive(Clone, Debug)]
pub enum QuickSearchAction {
    OpenNote {
        note_id: String,
        section_id: Option<String>,
    },
    GenerateLecture(RecapLecture),
    OpenRecapBrowser,
    ToggleTheme,
    OpenSettings,
    SignInRecap,
}

#[derive(Clone, Debug)]
pub struct QuickSearchHit {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub action: QuickSearchAction,
}

#[derive(Deserialize)]
struct HelperAuthOutput {
    host: String,
    cookie_header: String,
    #[serde(default)]
    cookies: Vec<lectureright_core::panopto::SavedCookie>,
}

pub fn theme_from_settings(settings: &AppSettings) -> Theme {
    let mode = match settings.theme_mode {
        StoredThemeMode::Dark => ThemeMode::Dark,
        StoredThemeMode::Light => ThemeMode::Light,
    };
    let rounding = match settings.rounding {
        StoredRounding::Square => Rounding::Square,
        StoredRounding::Subtle => Rounding::Subtle,
        StoredRounding::Rounded => Rounding::Rounded,
        StoredRounding::Round => Rounding::Round,
    };
    Theme::for_mode(mode)
        .with_font_size(settings.font_size)
        .with_rounding(rounding)
        .with_blur(settings.blur_enabled)
}

/// Central GPUI `Entity` owning LectureRight's application state and async workflows.
pub struct AppState {
    pub storage: Storage,
    pub account_epoch: u64,
    diagnostic_epoch: u64,
    pub reader_epoch: u64,
    library_epoch: u64,
    renaming: bool,
    pending_login: Option<auth::Login>,
    pub next_page: Option<u32>,
    pub settings: AppSettings,
    pub auth: AuthStatus,
    pub session: Option<PanoptoSession>,
    pub recap_lectures: Vec<RecapLecture>,
    pub recap_folders: Vec<RecapFolder>,
    pub recap_loading: bool,
    pub recap_error: Option<String>,
    pub recap_search: String,
    pub recap_folder_filter: Option<String>,
    pub recap_sort: LectureSort,
    pub library: LibraryIndex,
    library_error: Option<String>,
    pub collapsed_modules: HashSet<String>,
    pub active_route: Route,
    pub active_note: Option<StudyNote>,
    pub active_note_transcript: Option<String>,
    pub active_section_target: Option<String>,
    pub revealed_answers: HashSet<usize>,
    pub generation: Option<GenerationJob>,
    pub toasts: Vec<ToastItem>,
    pub modal: ActiveModal,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub diagnostic_text: Option<String>,
}

impl AppState {
    pub fn new(storage: Storage) -> Self {
        let settings = storage.load_settings();

        let (library, library_error) = match storage.ensure_sample_note_if_empty() {
            Ok(index) => (index, None),
            Err(err) => (LibraryIndex::default(), Some(err.to_string())),
        };

        let (active_route, active_note, active_note_transcript) =
            if let Some(first) = library.notes.first() {
                if let Ok((note, tr)) = storage.load_note_with_transcript(&first.id) {
                    (Route::NoteReader(first.id.clone()), Some(note), tr)
                } else {
                    (Route::RecapBrowser, None, None)
                }
            } else {
                (Route::RecapBrowser, None, None)
            };

        Self {
            storage,
            settings,
            auth: AuthStatus::SignedOut,
            session: None,
            account_epoch: 0,
            diagnostic_epoch: 0,
            reader_epoch: 0,
            library_epoch: 0,
            renaming: false,
            pending_login: None,
            next_page: None,
            recap_lectures: Vec::new(),
            recap_folders: Vec::new(),
            recap_loading: false,
            recap_error: None,
            recap_search: String::new(),
            recap_folder_filter: None,
            recap_sort: LectureSort::Newest,
            library,
            library_error,
            collapsed_modules: HashSet::new(),
            active_route,
            active_note,
            active_note_transcript,
            active_section_target: None,
            revealed_answers: HashSet::new(),
            generation: None,
            toasts: Vec::new(),
            modal: ActiveModal::None,
            sidebar_open: true,
            sidebar_width: 272.0,
            diagnostic_text: None,
        }
    }

    fn show_storage_warning(&mut self, cx: &mut Context<Self>) {
        if let Some(warning) = self.library.warning.take() {
            self.push_toast(
                "Library saved with a warning",
                Some(warning),
                ToastKind::Error,
                cx,
            );
        }
    }

    pub fn bootstrap(&mut self, cx: &mut Context<Self>) {
        if let Some(err) = self.library_error.take() {
            self.push_toast(
                "Library unavailable",
                Some(format!("{err}. For a missing or damaged index, run lectureright --recover-library. Progress and empty folders cannot be rebuilt.")),
                ToastKind::Error,
                cx,
            );
        }
        self.show_storage_warning(cx);
        cx.set_reduce_motion(self.settings.reduce_motion);
        self.retry_saved_session(cx);
    }

    pub fn push_toast(
        &mut self,
        strong: impl Into<String>,
        detail: Option<String>,
        kind: ToastKind,
        cx: &mut Context<Self>,
    ) {
        let id = uuid::Uuid::new_v4().to_string();
        self.toasts.push(ToastItem {
            id: id.clone(),
            strong: strong.into(),
            detail,
            kind,
            progress: None,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        cx.notify();

        // Auto-dismiss non-error toasts after 5 seconds.
        if kind != ToastKind::Error {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = this.update(cx, |st, cx| {
                    st.dismiss_toast(&id, cx);
                });
            })
            .detach();
        }
    }

    pub fn dismiss_toast(&mut self, id: &str, cx: &mut Context<Self>) {
        self.toasts.retain(|t| t.id != id);
        cx.notify();
    }

    pub fn open_modal(&mut self, modal: ActiveModal, cx: &mut Context<Self>) {
        self.modal = modal;
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.pending_login = None;
        self.modal = ActiveModal::None;
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    pub fn toggle_module_collapsed(&mut self, module_id: &str, cx: &mut Context<Self>) {
        if !self.collapsed_modules.remove(module_id) {
            self.collapsed_modules.insert(module_id.to_string());
        }
        cx.notify();
    }

    pub fn toggle_self_check(&mut self, idx: usize, cx: &mut Context<Self>) {
        if !self.revealed_answers.remove(&idx) {
            self.revealed_answers.insert(idx);
        }
        cx.notify();
    }

    pub fn open_recap_browser(&mut self, cx: &mut Context<Self>) {
        self.active_route = Route::RecapBrowser;
        self.active_section_target = None;
        cx.notify();
        if self.session.is_some() && self.recap_lectures.is_empty() && !self.recap_loading {
            self.refresh_recap(cx);
        }
    }

    pub fn open_note(&mut self, note_id: &str, cx: &mut Context<Self>) {
        self.open_note_at_section(note_id, None, cx);
    }
    pub fn open_note_at_section(
        &mut self,
        note_id: &str,
        section_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.active_section_target = None;
        match self.storage.load_note_with_transcript(note_id) {
            Ok((note, transcript)) => {
                self.active_note_transcript = transcript;
                self.active_note = Some(note);
                self.active_route = Route::NoteReader(note_id.to_string());
                self.revealed_answers.clear();
                self.reader_epoch += 1;
                self.active_section_target = section_id;
                cx.notify();
            }
            Err(e) => {
                self.push_toast(
                    "Could not open note",
                    Some(e.to_string()),
                    ToastKind::Error,
                    cx,
                );
            }
        }
    }

    fn install_index(&mut self, index: LibraryIndex, cx: &mut Context<Self>) {
        self.library_epoch += 1;
        self.library = index;
        self.show_storage_warning(cx);
    }

    pub fn set_completed(&mut self, key: &str, completed: bool, cx: &mut Context<Self>) {
        match self.storage.set_completed(key, completed) {
            Ok(index) => {
                self.install_index(index, cx);
            }
            Err(err) => self.push_toast(
                "Could not save lecture progress",
                Some(err.to_string()),
                ToastKind::Error,
                cx,
            ),
        }
        cx.notify();
    }

    pub fn set_recap_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.recap_search = query;
        cx.notify();
    }

    pub fn set_recap_folder_filter(&mut self, folder_id: Option<String>, cx: &mut Context<Self>) {
        self.recap_folder_filter = folder_id;
        cx.notify();
    }

    pub fn set_recap_sort(&mut self, sort: LectureSort, cx: &mut Context<Self>) {
        self.recap_sort = sort;
        cx.notify();
    }

    pub fn filtered_recap_lectures(&self) -> Vec<RecapLecture> {
        let q = self.recap_search.trim().to_lowercase();
        let mut list: Vec<RecapLecture> = self
            .recap_lectures
            .iter()
            .filter(|l| {
                if let Some(ref fid) = self.recap_folder_filter
                    && &l.folder_id != fid
                {
                    return false;
                }
                if !q.is_empty() {
                    let hay = format!(
                        "{} {} {}",
                        l.title.to_lowercase(),
                        l.module_name.to_lowercase(),
                        l.module_code.as_deref().unwrap_or("").to_lowercase()
                    );
                    if !hay.contains(&q) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        match self.recap_sort {
            LectureSort::Newest => {
                list.sort_by(|a, b| b.start_time.cmp(&a.start_time));
            }
            LectureSort::Title => {
                list.sort_by_key(|a| a.title.to_lowercase());
            }
        }
        list
    }

    fn persist_settings(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.storage.save_settings(&self.settings) {
            self.push_toast(
                "Settings applied for this session only",
                Some(err.to_string()),
                ToastKind::Error,
                cx,
            );
        }
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        next.theme_mode = match next.theme_mode {
            StoredThemeMode::Dark => StoredThemeMode::Light,
            StoredThemeMode::Light => StoredThemeMode::Dark,
        };
        self.apply_settings(next, cx);
    }

    pub fn apply_settings(&mut self, mut next: AppSettings, cx: &mut Context<Self>) {
        let host = match canonical_host(&next.panopto_host) {
            Ok(h) => h,
            Err(msg) => {
                self.push_toast("Invalid ReCap host", Some(msg.into()), ToastKind::Error, cx);
                return;
            }
        };
        if host != self.settings.panopto_host {
            self.invalidate_account();
            self.clear_disk_session(cx);
        }
        next.panopto_host = host;
        let animate = self.settings.theme_mode != next.theme_mode;
        self.settings = next;
        self.persist_settings(cx);
        cx.set_reduce_motion(self.settings.reduce_motion);
        Theme::apply(theme_from_settings(&self.settings), animate, cx);
        cx.notify();
    }

    pub fn move_note_to_module(
        &mut self,
        note_id: &str,
        raw_module_name: &str,
        existing: bool,
        cx: &mut Context<Self>,
    ) {
        let result = if existing {
            self.storage.move_to_existing(note_id, raw_module_name)
        } else {
            let (code, display) = normalize_module_name(raw_module_name);
            self.storage.move_note_to_module(note_id, &display, code)
        };
        match result {
            Ok((updated_note, updated_lib)) => {
                let display = updated_note.module_name.clone();
                self.install_index(updated_lib, cx);
                if self
                    .active_note
                    .as_ref()
                    .map(|n| n.id == note_id)
                    .unwrap_or(false)
                {
                    self.active_note = Some(updated_note);
                }
                self.modal = ActiveModal::None;
                self.push_toast(
                    "Moved note",
                    Some(format!("Filed under {display}")),
                    ToastKind::Success,
                    cx,
                );
            }
            Err(e) => {
                self.push_toast(
                    "Could not move note",
                    Some(e.to_string()),
                    ToastKind::Error,
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn rename_module(&mut self, module_id: &str, new_name: &str, cx: &mut Context<Self>) {
        if self.renaming || new_name.trim().is_empty() {
            return;
        }
        let module = module_id.to_owned();
        let name = new_name.trim().to_owned();
        let storage = self.storage.clone();
        let epoch = self.library_epoch;
        self.renaming = true;
        self.close_modal(cx);
        let task = crate::runtime::tokio_runtime()
            .spawn_blocking(move || storage.rename_module(&module, &name));
        cx.spawn(async move |this, cx| {
            let result = task.await.map_err(anyhow::Error::from).and_then(|r| r);
            let _ = this.update(cx, |st, cx| {
                st.renaming = false;
                match result {
                    Ok(index) => {
                        if epoch == st.library_epoch {
                            st.install_index(index, cx);
                        } else if let Ok(latest) = st.storage.load_library() {
                            st.install_index(latest, cx);
                        }
                        if let Some(note) = &mut st.active_note
                            && let Some(n) = st.library.notes.iter().find(|n| n.id == note.id)
                        {
                            note.module_name = n.module_name.clone();
                            note.module_code = n.module_code.clone();
                        }
                        st.push_toast("Module renamed", None, ToastKind::Success, cx);
                    }
                    Err(e) => st.push_toast(
                        "Could not rename module",
                        Some(e.to_string()),
                        ToastKind::Error,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub fn delete_note(&mut self, note_id: &str, cx: &mut Context<Self>) {
        if self.modal != ActiveModal::Delete(note_id.to_string()) {
            return;
        }
        self.close_modal(cx);
        match self.storage.delete_note(note_id) {
            Ok(updated_lib) => {
                self.library_epoch += 1;
                self.library = updated_lib;
                if self.active_note.as_ref().is_some_and(|n| n.id == note_id) {
                    self.active_note = None;
                    self.active_note_transcript = None;
                    self.active_route = Route::RecapBrowser;
                }
                if self.library.warning.is_some() {
                    self.show_storage_warning(cx);
                } else {
                    self.push_toast("Deleted study note", None, ToastKind::Info, cx);
                }
            }
            Err(e) => {
                self.push_toast(
                    "Could not delete note",
                    Some(e.to_string()),
                    ToastKind::Error,
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// Ranked metadata search for the `Ctrl+K` Quick Switcher.
    pub fn quick_search(&self, query: &str) -> Vec<QuickSearchHit> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();

        for note in &self.library.notes {
            let note_match = q.is_empty()
                || note.title.to_lowercase().contains(&q)
                || note.module_name.to_lowercase().contains(&q)
                || note
                    .module_code
                    .as_ref()
                    .is_some_and(|c| c.to_lowercase().contains(&q));
            if note_match {
                hits.push(QuickSearchHit {
                    title: note.title.clone(),
                    subtitle: note.module_name.clone(),
                    badge: note
                        .module_code
                        .clone()
                        .unwrap_or_else(|| "Note".to_string()),
                    action: QuickSearchAction::OpenNote {
                        note_id: note.id.clone(),
                        section_id: None,
                    },
                });
            }

            if !q.is_empty() {
                for (sec_id, heading) in &note.section_headings {
                    if heading.to_lowercase().contains(&q) {
                        hits.push(QuickSearchHit {
                            title: heading.clone(),
                            subtitle: format!("Section in {}", note.title),
                            badge: "Section".to_string(),
                            action: QuickSearchAction::OpenNote {
                                note_id: note.id.clone(),
                                section_id: Some(sec_id.clone()),
                            },
                        });
                    }
                }
                for term in &note.glossary_terms {
                    if term.to_lowercase().contains(&q) {
                        hits.push(QuickSearchHit {
                            title: term.clone(),
                            subtitle: format!("Glossary in {}", note.title),
                            badge: "Glossary".to_string(),
                            action: QuickSearchAction::OpenNote {
                                note_id: note.id.clone(),
                                section_id: Some("glossary".to_string()),
                            },
                        });
                    }
                }
            }
        }

        // Cached ReCap lectures
        let mut remote = Vec::new();
        for lec in &self.recap_lectures {
            if !q.is_empty()
                && (lec.title.to_lowercase().contains(&q)
                    || lec.module_name.to_lowercase().contains(&q)
                    || lec
                        .module_code
                        .as_ref()
                        .is_some_and(|c| c.to_lowercase().contains(&q)))
            {
                let existing = self
                    .session
                    .as_ref()
                    .and_then(|s| self.library.find_note_by_session(&s.host, &lec.id));
                let verb = if existing.is_some() {
                    "Open notes"
                } else {
                    "Generate notes"
                };
                remote.push(QuickSearchHit {
                    title: lec.title.clone(),
                    subtitle: format!("{verb} · {}", lec.module_name),
                    badge: "ReCap".to_string(),
                    action: match existing {
                        Some(note) => QuickSearchAction::OpenNote {
                            note_id: note.id.clone(),
                            section_id: None,
                        },
                        None => QuickSearchAction::GenerateLecture(lec.clone()),
                    },
                });
            }
        }

        // Quick commands
        let commands = [
            (
                "Browse Panopto ReCap Lectures",
                "View and generate notes from your ReCap recordings",
                QuickSearchAction::OpenRecapBrowser,
            ),
            (
                "Sign in to Panopto ReCap",
                "Open Newcastle University ReCap SSO sign-in window",
                QuickSearchAction::SignInRecap,
            ),
            (
                "Toggle Light / Dark Theme",
                "Crossfade between Sonora Dark and Sonora Light",
                QuickSearchAction::ToggleTheme,
            ),
            (
                "Open Settings",
                "Configure theme, typography, Panopto host, and local CLI agent",
                QuickSearchAction::OpenSettings,
            ),
        ];

        let mut matched = Vec::new();
        for (title, subtitle, action) in commands {
            if q.is_empty()
                || title.to_lowercase().contains(&q)
                || subtitle.to_lowercase().contains(&q)
            {
                matched.push(QuickSearchHit {
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    badge: "Command".to_string(),
                    action,
                });
            }
        }

        let rank = |h: &QuickSearchHit| {
            let title = h.title.to_lowercase();
            if title == q {
                0
            } else if title.starts_with(&q) {
                1
            } else if title.contains(&q) {
                2
            } else {
                3
            }
        };
        // Reserve room for matching commands and the four best recordings,
        // then fill any remaining slots by relevance across the whole cache.
        remote.sort_by_cached_key(rank);
        let extra = remote.split_off(remote.len().min(4));
        hits.extend(extra);
        hits.sort_by_cached_key(rank);
        hits.truncate(16 - matched.len() - remote.len());
        hits.extend(remote);
        hits.extend(matched);
        hits.sort_by_cached_key(rank);
        hits
    }
}

fn resolve_auth_helper_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("lectureright-auth");
        if sibling.exists() {
            return sibling;
        }
    }
    PathBuf::from("lectureright-auth")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let st = AppState::new(Storage::at_root(dir.path().into()).unwrap());
        (dir, st)
    }

    fn lecture(i: usize) -> RecapLecture {
        RecapLecture {
            id: i.to_string(),
            title: format!("Settings lecture {i}"),
            folder_id: (i % 13).to_string(),
            folder_raw_name: "Course".into(),
            module_code: None,
            module_name: "Course".into(),
            start_time: None,
            duration_seconds: None,
            viewer_url: String::new(),
            has_captions_hint: false,
        }
    }

    #[test]
    fn search_and_page_merge_reach_every_recording() {
        let (_dir, mut st) = state();
        let folders = (0..13)
            .map(|i| RecapFolder {
                id: i.to_string(),
                raw_name: "Course".into(),
                module_code: None,
                display_name: format!("Course {i}"),
            })
            .collect();
        st.accept_page(0, ((0..150).map(lecture).collect(), folders));
        st.accept_page(1, ((140..235).map(lecture).collect(), vec![]));
        assert_eq!(st.recap_lectures.len(), 235);
        assert_eq!(st.recap_folders.len(), 13);
        st.recap_folder_filter = Some("12".into());
        assert!(!st.filtered_recap_lectures().is_empty());
        assert_eq!(
            st.quick_search("lecture 234")[0].title,
            "Settings lecture 234"
        );
        st.library.notes = vec![st.library.notes[0].clone(); 25];
        for note in &mut st.library.notes {
            note.title = "Settings".into();
        }
        let results = st.quick_search("settings");
        assert_eq!(results.len(), 16);
        assert!(
            results
                .iter()
                .any(|r| matches!(r.action, QuickSearchAction::OpenSettings))
        );
        assert!(
            results
                .iter()
                .any(|r| matches!(r.action, QuickSearchAction::GenerateLecture(_)))
        );
        st.accept_page(2, (vec![lecture(234)], vec![]));
        assert!(st.next_page.is_none());
        st.accept_page(0, (vec![], vec![]));
        assert!(st.recap_lectures.is_empty());
    }

    #[test]
    fn account_change_isolates_callbacks_and_keeps_local_notes() {
        let (_dir, mut st) = state();
        assert!(!st.can_regenerate());
        st.active_note_transcript = Some("Real lecture text".into());
        assert!(st.can_regenerate());
        st.recap_search = "account A".into();
        st.recap_folder_filter = Some("old".into());
        st.recap_lectures.push(lecture(0));
        st.diagnostic_text = Some("old report".into());
        let epoch = st.account_epoch;
        let diag = st.diagnostic_epoch;
        st.invalidate_account();
        assert_ne!(epoch, st.account_epoch);
        assert_ne!(diag, st.diagnostic_epoch);
        assert!(st.recap_lectures.is_empty() && st.recap_search.is_empty());
        assert!(st.recap_folder_filter.is_none() && st.diagnostic_text.is_none());
        assert!(st.active_note.is_some());
    }

    #[test]
    fn startup_does_not_trust_disk_session() {
        let (dir, st) = state();
        st.storage
            .save_session(&PanoptoSession::from_cookie_header(
                "tenant.test",
                ".ASPXAUTH=fixture",
            ))
            .unwrap();
        let reopened = AppState::new(Storage::at_root(dir.path().into()).unwrap());
        assert_eq!(reopened.auth, AuthStatus::SignedOut);
        assert!(reopened.session.is_none());
    }
}

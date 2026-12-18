use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::Context;
use lectureright_core::generator::{GenerationRequest, generate_study_note};
use lectureright_core::note::{NoteSource, StudyNote};
use lectureright_core::panopto::{
    PanoptoClient, PanoptoSession, RecapFolder, RecapLecture, normalize_module_name, sanitize_host,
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
            Self::GeneratingNotes => "Distilling with Hydrogen High…",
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
    cancel_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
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
        let session = storage.load_session();
        let (library, library_error) = match storage.ensure_sample_note_if_empty() {
            Ok(index) => (index, None),
            Err(err) => (LibraryIndex::default(), Some(err.to_string())),
        };

        let auth = match &session {
            Some(s) => AuthStatus::SignedIn {
                host: s.host.clone(),
            },
            None => AuthStatus::SignedOut,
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
            auth,
            session,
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
        if self.session.is_some() {
            self.refresh_recap(cx);
        }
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
        match self.storage.load_note_with_transcript(note_id) {
            Ok((note, transcript)) => {
                self.active_note_transcript = transcript;
                self.active_note = Some(note);
                self.active_route = Route::NoteReader(note_id.to_string());
                self.revealed_answers.clear();
                self.active_section_target = None;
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

    pub fn open_note_at_section(
        &mut self,
        note_id: &str,
        section_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.open_note(note_id, cx);
        self.active_section_target = section_id;
        cx.notify();
    }

    pub fn set_completed(&mut self, key: &str, completed: bool, cx: &mut Context<Self>) {
        match self.storage.set_completed(key, completed) {
            Ok(index) => {
                self.library = index;
                self.show_storage_warning(cx);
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
                if let Some(ref fid) = self.recap_folder_filter {
                    if &l.folder_id != fid {
                        return false;
                    }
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
                list.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
            }
        }
        list
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.settings.theme_mode = match self.settings.theme_mode {
            StoredThemeMode::Dark => StoredThemeMode::Light,
            StoredThemeMode::Light => StoredThemeMode::Dark,
        };
        let _ = self.storage.save_settings(&self.settings);
        let next_theme = theme_from_settings(&self.settings);
        Theme::fade(next_theme, cx);
        cx.notify();
    }

    pub fn apply_settings(&mut self, next: AppSettings, cx: &mut Context<Self>) {
        let mode_changed = self.settings.theme_mode != next.theme_mode;
        self.settings = next;
        let _ = self.storage.save_settings(&self.settings);
        cx.set_reduce_motion(self.settings.reduce_motion);
        let target_theme = theme_from_settings(&self.settings);
        if mode_changed {
            Theme::fade(target_theme, cx);
        } else {
            cx.set_global(target_theme);
            cx.refresh_windows();
        }
        cx.notify();
    }

    /// Spawn the isolated WebKitGTK `lectureright-auth` helper window for Newcastle ReCap SSO.
    pub fn sign_in_with_webview(&mut self, cx: &mut Context<Self>) {
        if matches!(self.auth, AuthStatus::SigningIn) {
            return;
        }
        let host = sanitize_host(&self.settings.panopto_host);
        self.auth = AuthStatus::SigningIn;
        self.recap_error = None;
        cx.notify();

        let helper_bin = resolve_auth_helper_binary();
        let host_clone = host.clone();
        let rx = spawn_tokio(async move {
            let output = Command::new(&helper_bin)
                .arg("--host")
                .arg(&host_clone)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .await
                .map_err(|e| {
                    format!(
                        "Could not launch `{}` ({e}). Build with `cargo build --workspace` or use Paste Session Cookie.",
                        helper_bin.display()
                    )
                })?;

            if !output.status.success() {
                if output.status.code() == Some(2) {
                    return Err("Sign-in window closed before completing SSO.".to_string());
                }
                let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    format!("Sign-in helper exited with status {}", output.status)
                } else {
                    err
                });
            }

            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let parsed: HelperAuthOutput = serde_json::from_str(&stdout)
                .map_err(|e| format!("Invalid session JSON from sign-in helper: {e}"))?;

            Ok(PanoptoSession {
                host: sanitize_host(&parsed.host),
                cookie_header: parsed.cookie_header,
                cookies: parsed.cookies,
                captured_at: chrono::Utc::now().to_rfc3339(),
            })
        });

        cx.spawn(async move |this, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err("Sign-in task aborted.".to_string()));
            let _ = this.update(cx, |st, cx| match result {
                Ok(session) => {
                    let host = session.host.clone();
                    let _ = st.storage.save_session(&session);
                    st.settings.panopto_host = host.clone();
                    let _ = st.storage.save_settings(&st.settings);
                    st.session = Some(session);
                    st.auth = AuthStatus::SignedIn { host: host.clone() };
                    st.push_toast(
                        "Signed in to Panopto ReCap",
                        Some(format!("Connected to {host}")),
                        ToastKind::Success,
                        cx,
                    );
                    st.refresh_recap(cx);
                }
                Err(msg) => {
                    st.auth = AuthStatus::SignedOut;
                    st.recap_error = Some(msg.clone());
                    st.push_toast(
                        "ReCap sign-in incomplete",
                        Some(msg),
                        ToastKind::Warning,
                        cx,
                    );
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Fallback: connect directly using a pasted Panopto Cookie header.
    pub fn connect_with_cookie(
        &mut self,
        host: String,
        cookie_header: String,
        cx: &mut Context<Self>,
    ) {
        let host = sanitize_host(&host);
        if cookie_header.trim().is_empty() {
            self.push_toast(
                "Missing cookie header",
                Some("Paste your .ASPXAUTH cookie from recap.cloud.panopto.eu.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        }
        let session = PanoptoSession::from_cookie_header(host.clone(), cookie_header);
        if let Err(e) = self.storage.save_session(&session) {
            self.push_toast(
                "Could not save session",
                Some(e.to_string()),
                ToastKind::Error,
                cx,
            );
            return;
        }
        self.settings.panopto_host = host.clone();
        let _ = self.storage.save_settings(&self.settings);
        self.session = Some(session);
        self.auth = AuthStatus::SignedIn { host };
        self.modal = ActiveModal::None;
        self.refresh_recap(cx);
        cx.notify();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        let _ = self.storage.clear_session();
        self.session = None;
        self.auth = AuthStatus::SignedOut;
        self.recap_lectures.clear();
        self.recap_folders.clear();
        self.recap_error = None;
        self.push_toast(
            "Signed out of ReCap",
            Some("Local saved notes remain in your module library.".into()),
            ToastKind::Info,
            cx,
        );
        cx.notify();
    }

    pub fn refresh_recap(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.recap_loading = true;
        self.recap_error = None;
        cx.notify();

        let rx = spawn_tokio(async move {
            let client = PanoptoClient::new(session)?;
            client.list_lectures(None, None, 0, 150).await
        });

        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |st, cx| {
                st.recap_loading = false;
                match result {
                    Ok(Ok((lectures, folders))) => {
                        st.recap_lectures = lectures;
                        st.recap_folders = folders;
                        st.recap_error = None;
                    }
                    Ok(Err(err)) => {
                        let is_expired = matches!(
                            err,
                            lectureright_core::panopto::PanoptoError::SessionExpired
                        );
                        if is_expired {
                            st.auth = AuthStatus::SignedOut;
                        }
                        st.recap_error = Some(err.to_string());
                        st.push_toast(
                            "ReCap fetch failed",
                            Some(err.to_string()),
                            ToastKind::Error,
                            cx,
                        );
                    }
                    Err(_) => {
                        st.recap_error = Some("Background ReCap fetch aborted.".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn run_diagnostic(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            self.diagnostic_text = Some("Not signed into Panopto ReCap.".to_string());
            cx.notify();
            return;
        };
        let rx = spawn_tokio(async move {
            match PanoptoClient::new(session) {
                Ok(client) => client.diagnostic_report().await,
                Err(e) => format!("Client init error: {e}"),
            }
        });
        cx.spawn(async move |this, cx| {
            if let Ok(report) = rx.await {
                let _ = this.update(cx, |st, cx| {
                    st.diagnostic_text = Some(report);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn generate_notes_for_lecture(&mut self, lecture: RecapLecture, cx: &mut Context<Self>) {
        if self.generation.is_some() {
            self.push_toast(
                "Generation already in progress",
                Some("Wait for the current lecture to finish or cancel it first.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        }
        let Some(session) = self.session.clone() else {
            self.push_toast(
                "Not signed in",
                Some("Sign in to Panopto ReCap before downloading audio.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        };

        let (cancel_tx, cancel_rx) = oneshot::channel();
        let job_id = uuid::Uuid::new_v4().to_string();
        self.generation = Some(GenerationJob {
            job_id: job_id.clone(),
            session_id: Some(lecture.id.clone()),
            title: lecture.title.clone(),
            module_name: lecture.module_name.clone(),
            stage: GenerationStage::PreparingModels,
            cancel_tx: Arc::new(Mutex::new(Some(cancel_tx))),
        });
        cx.notify();

        let agy_bin = self.settings.agy_binary.clone();
        let model = self.settings.agy_model.clone();
        let storage = self.storage.clone();
        let host = session.host.clone();

        let session_id = lecture.id.clone();
        let prompt = transcription::vocabulary(&lecture, &self.library);
        let (stages, mut updates) = tokio::sync::mpsc::unbounded_channel();
        let transcript_rx = spawn_tokio(async move {
            let mut cancel_rx = cancel_rx;
            let prepare = async {
                let models = transcription::prepare_models()
                    .await
                    .map_err(|e| format!("Model setup failed: {e}"))?;
                let _ = stages.send(GenerationStage::DownloadingAudio);
                let client = PanoptoClient::new(session).map_err(|e| e.to_string())?;
                let audio = client
                    .download_audio(&session_id)
                    .await
                    .map_err(|e| e.to_string())?;
                let _ = stages.send(GenerationStage::Transcribing);
                transcription::transcribe(&models, audio.path(), &prompt)
                    .await
                    .map_err(|e| e.to_string())
            };
            tokio::select! {
                _ = &mut cancel_rx => Err("Cancelled".to_owned()),
                result = prepare => result.map(|text| (text, cancel_rx)),
            }
        });

        cx.spawn(async move |this, cx| {
            while let Some(stage) = updates.recv().await {
                let _ = this.update(cx, |st, cx| {
                    if let Some(job) = st.generation.as_mut().filter(|job| job.job_id == job_id) {
                        job.stage = stage;
                        cx.notify();
                    }
                });
            }
            let (transcript, cancel_rx) = match transcript_rx
                .await
                .unwrap_or_else(|_| Err("Audio task stopped unexpectedly".into()))
            {
                Ok(result) => result,
                Err(err) => {
                    let _ = this.update(cx, |st, cx| {
                        if st
                            .generation
                            .as_ref()
                            .is_some_and(|job| job.job_id == job_id)
                        {
                            st.generation = None;
                            st.push_toast(
                                "Lecture transcription failed",
                                Some(err),
                                ToastKind::Error,
                                cx,
                            );
                        }
                    });
                    return;
                }
            };

            // Advance progress stage to Hydrogen High distillation.
            let still_running = this
                .update(cx, |st, cx| {
                    if let Some(ref mut job) = st.generation {
                        if job.job_id == job_id {
                            job.stage = GenerationStage::GeneratingNotes;
                            cx.notify();
                            return true;
                        }
                    }
                    false
                })
                .unwrap_or(false);

            if !still_running {
                return;
            }

            let req = GenerationRequest {
                lecture_title: lecture.title.clone(),
                module_code: lecture.module_code.clone(),
                module_name: lecture.module_name.clone(),
                lecture_date: lecture.start_time.clone(),
                duration_minutes: lecture.duration_seconds.map(|s| (s / 60).max(1) as u32),
                source: NoteSource::Panopto {
                    host,
                    session_id: lecture.id.clone(),
                    folder_id: Some(lecture.folder_id.clone()),
                    viewer_url: Some(lecture.viewer_url.clone()),
                },
                transcript_text: transcript.clone(),
            };

            let gen_rx = spawn_tokio(async move {
                generate_study_note(&agy_bin, &model, &req, Some(cancel_rx)).await
            });

            let gen_res = gen_rx.await;
            let _ = this.update(cx, |st, cx| {
                if !st
                    .generation
                    .as_ref()
                    .is_some_and(|job| job.job_id == job_id)
                {
                    return;
                }
                match gen_res {
                    Ok(Ok(note)) => {
                        if let Some(ref mut job) = st.generation {
                            job.stage = GenerationStage::Saving;
                        }
                        match storage.save_note(&note, Some(&transcript)) {
                            Ok(updated_library) => {
                                let note_id = note.id.clone();
                                let module_label = note.module_name.clone();
                                st.library = updated_library;
                                st.show_storage_warning(cx);
                                st.generation = None;
                                st.active_note = Some(note);
                                st.active_note_transcript = Some(transcript);
                                st.active_route = Route::NoteReader(note_id);
                                st.revealed_answers.clear();
                                st.push_toast(
                                    "Study notes ready",
                                    Some(format!("Filed under {module_label}")),
                                    ToastKind::Success,
                                    cx,
                                );
                            }
                            Err(e) => {
                                st.generation = None;
                                st.push_toast(
                                    "Could not save study notes",
                                    Some(e.to_string()),
                                    ToastKind::Error,
                                    cx,
                                );
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        st.generation = None;
                        st.push_toast(
                            "Note generation failed",
                            Some(err.to_string()),
                            ToastKind::Error,
                            cx,
                        );
                    }
                    Err(_) => {
                        st.generation = None;
                    }
                }
            });
        })
        .detach();
    }

    pub fn regenerate_active_note(&mut self, cx: &mut Context<Self>) {
        let Some(note) = self.active_note.clone() else {
            return;
        };
        let Some(plain_text) = self
            .active_note_transcript
            .clone()
            .filter(|text| !text.trim().is_empty())
        else {
            self.push_toast(
                "No cached transcript",
                Some("Re-generate this lecture from the Panopto ReCap browser.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        };
        if self.generation.is_some() {
            self.push_toast(
                "Generation already in progress",
                Some("Wait for the current lecture to finish or cancel it first.".into()),
                ToastKind::Warning,
                cx,
            );
            return;
        }
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let job_id = uuid::Uuid::new_v4().to_string();
        self.generation = Some(GenerationJob {
            job_id,
            session_id: None,
            title: note.title.clone(),
            module_name: note.module_name.clone(),
            stage: GenerationStage::GeneratingNotes,
            cancel_tx: Arc::new(Mutex::new(Some(cancel_tx))),
        });
        self.modal = ActiveModal::None;
        cx.notify();

        let agy_bin = self.settings.agy_binary.clone();
        let model = self.settings.agy_model.clone();
        let storage = self.storage.clone();

        let req = GenerationRequest {
            lecture_title: note.title,
            module_code: note.module_code,
            module_name: note.module_name,
            lecture_date: note.lecture_date,
            duration_minutes: note.duration_minutes,
            source: note.source,
            transcript_text: plain_text.clone(),
        };

        let gen_rx = spawn_tokio(async move {
            generate_study_note(&agy_bin, &model, &req, Some(cancel_rx)).await
        });

        cx.spawn(async move |this, cx| {
            let gen_res = gen_rx.await;
            let _ = this.update(cx, |st, cx| match gen_res {
                Ok(Ok(note)) => match storage.save_note(&note, Some(&plain_text)) {
                    Ok(updated_library) => {
                        let note_id = note.id.clone();
                        let module_label = note.module_name.clone();
                        st.library = updated_library;
                        st.show_storage_warning(cx);
                        st.generation = None;
                        st.active_note = Some(note);
                        st.active_note_transcript = Some(plain_text);
                        st.active_route = Route::NoteReader(note_id);
                        st.revealed_answers.clear();
                        st.push_toast(
                            "Study notes generated",
                            Some(format!("Filed under {module_label}")),
                            ToastKind::Success,
                            cx,
                        );
                    }
                    Err(e) => {
                        st.generation = None;
                        st.push_toast(
                            "Could not save notes",
                            Some(e.to_string()),
                            ToastKind::Error,
                            cx,
                        );
                    }
                },
                Ok(Err(err)) => {
                    st.generation = None;
                    st.push_toast(
                        "Note generation failed",
                        Some(err.to_string()),
                        ToastKind::Error,
                        cx,
                    );
                }
                Err(_) => {
                    st.generation = None;
                }
            });
        })
        .detach();
    }

    pub fn cancel_generation(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.generation.take() {
            if let Ok(mut guard) = job.cancel_tx.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
            self.push_toast("Cancelled generation", Some(job.title), ToastKind::Info, cx);
        }
        cx.notify();
    }

    pub fn move_note_to_module(
        &mut self,
        note_id: &str,
        raw_module_name: &str,
        cx: &mut Context<Self>,
    ) {
        let (code, display) = normalize_module_name(raw_module_name);
        match self.storage.move_note_to_module(note_id, &display, code) {
            Ok((updated_note, updated_lib)) => {
                self.library = updated_lib;
                self.show_storage_warning(cx);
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
        match self.storage.rename_module(module_id, new_name) {
            Ok(updated_lib) => {
                self.library = updated_lib;
                self.show_storage_warning(cx);
                if let Some(ref active) = self.active_note {
                    if let Ok(reloaded) = self.storage.load_note(&active.id) {
                        self.active_note = Some(reloaded);
                    }
                }
                self.modal = ActiveModal::None;
                self.push_toast(
                    "Module renamed",
                    Some(new_name.to_string()),
                    ToastKind::Success,
                    cx,
                );
            }
            Err(e) => {
                self.push_toast(
                    "Could not rename module",
                    Some(e.to_string()),
                    ToastKind::Error,
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn delete_note(&mut self, note_id: &str, cx: &mut Context<Self>) {
        match self.storage.delete_note(note_id) {
            Ok(updated_lib) => {
                self.library = updated_lib;
                if self.active_route == Route::NoteReader(note_id.to_string()) {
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

    /// Instant metadata fuzzy search for the `Ctrl+K` Quick Switcher.
    pub fn quick_search(&self, query: &str) -> Vec<QuickSearchHit> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();

        for note in &self.library.notes {
            let note_match = q.is_empty()
                || note.title.to_lowercase().contains(&q)
                || note.module_name.to_lowercase().contains(&q);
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
        for lec in self.recap_lectures.iter().take(40) {
            if !q.is_empty()
                && (lec.title.to_lowercase().contains(&q)
                    || lec.module_name.to_lowercase().contains(&q))
            {
                hits.push(QuickSearchHit {
                    title: lec.title.clone(),
                    subtitle: format!("Generate notes · {}", lec.module_name),
                    badge: "ReCap".to_string(),
                    action: QuickSearchAction::GenerateLecture(lec.clone()),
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
                "Configure theme, typography, Panopto host, and Hydrogen High model",
                QuickSearchAction::OpenSettings,
            ),
        ];

        for (title, subtitle, action) in commands {
            if q.is_empty()
                || title.to_lowercase().contains(&q)
                || subtitle.to_lowercase().contains(&q)
            {
                hits.push(QuickSearchHit {
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    badge: "Command".to_string(),
                    action,
                });
            }
        }

        hits.truncate(16);
        hits
    }
}

fn resolve_auth_helper_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("lectureright-auth");
            if sibling.exists() {
                return sibling;
            }
        }
    }
    PathBuf::from("lectureright-auth")
}

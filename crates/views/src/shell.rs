//! Root Sonora application shell composing the custom title bar, left module sidebar,
//! active workspace (ReCap Browser or Custom Study Note Reader), toast stack, and modal layer.

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use state::{ActiveModal, AppState, Route, ToastKind};
use ui::{ActiveTheme as _, Scrollbar, TextInputState, Toast};

use crate::agent_settings::AgentSettings;
use crate::modals::{ModalInputs, render_active_modal};
use crate::reader::render_note_reader;
use crate::recap_browser::render_recap_browser;
use crate::sidebar::render_sidebar;
use crate::title_bar::render_title_bar;

pub struct LectureRightShell {
    app_state: Entity<AppState>,
    root_focus: FocusHandle,
    sidebar_scroll: Scrollbar,
    browser_scroll: Scrollbar,
    reader_scroll: Scrollbar,
    reader_mode: bool,
    entered_fullscreen: bool,
    recap_search_input: Entity<TextInputState>,
    modal_inputs: ModalInputs,
    last_modal: ActiveModal,
    account_epoch: u64,
    reader_epoch: u64,
}

impl LectureRightShell {
    pub fn new(app_state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = app_state.read(cx).settings.clone();

        let recap_search_input =
            cx.new(|cx| TextInputState::new("Filter lectures by title or module…", cx));
        let quick_query = cx
            .new(|cx| TextInputState::new("Type a note, heading, glossary term, or command…", cx));
        let cookie_host = cx.new(|cx| {
            TextInputState::new("recap.cloud.panopto.eu", cx)
                .with_value(settings.panopto_host.clone())
        });
        let cookie_header =
            cx.new(|cx| TextInputState::new(".ASPXAUTH=...; csrfToken=...", cx).secret());
        let module_input =
            cx.new(|cx| TextInputState::new("e.g. CSC2031 — Security & Paradigms", cx));
        let settings_host = cx.new(|cx| {
            TextInputState::new("recap.cloud.panopto.eu", cx)
                .with_value(settings.panopto_host.clone())
        });
        let settings_agent = cx.new(|cx| AgentSettings::new(&settings, cx));

        let root_focus = cx.focus_handle();
        root_focus.focus(window, cx);

        cx.observe(&quick_query, |_, _, cx| cx.notify()).detach();
        cx.observe(&app_state, |this, state, cx| {
            let current_modal = state.read(cx).modal.clone();
            if this.account_epoch != state.read(cx).account_epoch {
                this.account_epoch = state.read(cx).account_epoch;
                this.recap_search_input.update(cx, |i, cx| i.clear(cx));
                this.modal_inputs
                    .quick_query
                    .update(cx, |i, cx| i.clear(cx));
                this.browser_scroll = Scrollbar::new();
            }
            if this.last_modal == ActiveModal::PasteCookie
                && current_modal != ActiveModal::PasteCookie
            {
                this.modal_inputs
                    .cookie_header
                    .update(cx, |i, cx| i.clear(cx));
            }
            if current_modal != this.last_modal {
                this.sync_modal_inputs(&current_modal, state, cx);
                this.last_modal = current_modal;
            }
            cx.notify();
        })
        .detach();

        Self {
            app_state,
            root_focus,
            sidebar_scroll: Scrollbar::new(),
            browser_scroll: Scrollbar::new(),
            reader_scroll: Scrollbar::new(),
            reader_mode: false,
            entered_fullscreen: false,
            recap_search_input,
            modal_inputs: ModalInputs {
                quick_query,
                cookie_host,
                cookie_header,
                module_input,
                settings_host,
                settings_agent,
                transcript_scroll: Scrollbar::new(),
            },
            last_modal: ActiveModal::None,
            account_epoch: 0,
            reader_epoch: 0,
        }
    }

    fn sync_modal_inputs(
        &self,
        modal: &ActiveModal,
        state: Entity<AppState>,
        cx: &mut Context<Self>,
    ) {
        let st = state.read(cx);
        match modal {
            ActiveModal::QuickSwitcher => {
                self.modal_inputs
                    .quick_query
                    .update(cx, |i, cx| i.clear(cx));
            }
            ActiveModal::PasteCookie => {
                let host = st.settings.panopto_host.clone();
                self.modal_inputs
                    .cookie_host
                    .update(cx, |i, cx| i.set_value(host, cx));
                self.modal_inputs
                    .cookie_header
                    .update(cx, |i, cx| i.clear(cx));
            }
            ActiveModal::Settings => {
                let host = st.settings.panopto_host.clone();
                let settings = st.settings.clone();
                self.modal_inputs
                    .settings_host
                    .update(cx, |i, cx| i.set_value(host, cx));
                self.modal_inputs
                    .settings_agent
                    .update(cx, |agent, cx| agent.reset(&settings, cx));
            }
            ActiveModal::RenameModule(mod_id) => {
                let cur = st
                    .library
                    .modules
                    .iter()
                    .find(|m| &m.id == mod_id)
                    .map(|m| m.name.clone())
                    .unwrap_or_default();
                self.modal_inputs
                    .module_input
                    .update(cx, |i, cx| i.set_value(cur, cx));
            }
            ActiveModal::MoveModule(_) => {
                self.modal_inputs
                    .module_input
                    .update(cx, |i, cx| i.clear(cx));
            }
            _ => {}
        }
    }

    fn toggle_reader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reader_mode = !self.reader_mode;
        if self.reader_mode {
            self.entered_fullscreen = !window.is_fullscreen();
            if self.entered_fullscreen {
                window.toggle_fullscreen();
            }
        } else if self.entered_fullscreen && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.root_focus.focus(window, cx);
        cx.notify();
    }

    fn handle_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;

        if ks.key == "escape" {
            let has_modal = self.app_state.read(cx).modal != ActiveModal::None;
            if has_modal {
                self.app_state.update(cx, |s, cx| s.close_modal(cx));
                self.root_focus.focus(window, cx);
            } else if self.reader_mode {
                self.toggle_reader(window, cx);
            }
            return;
        }

        if ctrl && !self.reader_mode {
            match ks.key.as_str() {
                "k" => {
                    self.app_state
                        .update(cx, |s, cx| s.open_modal(ActiveModal::QuickSwitcher, cx));
                    let handle = self
                        .modal_inputs
                        .quick_query
                        .read(cx)
                        .focus_handle()
                        .clone();
                    handle.focus(window, cx);
                }
                "b" => {
                    self.app_state.update(cx, |s, cx| s.toggle_sidebar(cx));
                }
                "," => {
                    self.app_state
                        .update(cx, |s, cx| s.open_modal(ActiveModal::Settings, cx));
                }
                _ => {}
            }
        }
    }
}

impl Render for LectureRightShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = self.app_state.read(cx);
        if self.reader_epoch != st.reader_epoch {
            self.reader_epoch = st.reader_epoch;
            self.reader_scroll = Scrollbar::new();
        }
        let job = st
            .generation
            .as_ref()
            .filter(|_| {
                self.reader_mode || st.active_route != Route::RecapBrowser || st.session.is_none()
            })
            .map(|job| (job.job_id.clone(), job.stage.label()));
        let cancel = self.app_state.clone();
        let sidebar_open = st.sidebar_open && !self.reader_mode;
        let sidebar_w = if sidebar_open { st.sidebar_width } else { 0.0 };
        let route = st.active_route.clone();
        let toasts = st.toasts.clone();

        let content_w = px((f32::from(window.viewport_size().width) - sidebar_w).max(320.0));

        let workspace = match route {
            Route::RecapBrowser => render_recap_browser(
                &self.app_state,
                &self.recap_search_input,
                &self.browser_scroll,
                cx,
            )
            .into_any_element(),
            Route::NoteReader(_) => render_note_reader(
                &self.app_state,
                &self.reader_scroll,
                content_w,
                self.reader_mode,
                ui::Button::new("toggle-reader")
                    .small()
                    .secondary()
                    .label(if self.reader_mode {
                        "Exit reader"
                    } else {
                        "Reader view"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_reader(window, cx))),
                cx,
            )
            .into_any_element(),
        };

        let modal_overlay = render_active_modal(&self.app_state, &self.modal_inputs, cx);

        let toast_stack = (!toasts.is_empty()).then(|| {
            div()
                .absolute()
                .right(px(20.0))
                .bottom(px(20.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(toasts.into_iter().map(|t| {
                    let tint = match t.kind {
                        ToastKind::Info => theme.status_info,
                        ToastKind::Success => theme.status_success,
                        ToastKind::Warning => theme.status_warning,
                        ToastKind::Error => theme.status_error,
                    };
                    let st_dismiss = self.app_state.clone();
                    let tid = t.id.clone();
                    Toast::new(SharedString::from(format!("toast-{}", t.id)), t.strong)
                        .tint(tint)
                        .when_some(t.detail, |toast, d| toast.detail(d))
                        .when_some(t.progress, |toast, p| toast.progress(p))
                        .on_dismiss(move |_, _, cx| {
                            st_dismiss.update(cx, |s, cx| s.dismiss_toast(&tid, cx));
                        })
                }))
        });

        div()
            .id("lectureright-root")
            .track_focus(&self.root_focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family)
            .on_key_down(cx.listener(Self::handle_global_key_down))
            .when(!self.reader_mode, |root| {
                root.child(render_title_bar(&self.app_state, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .when(sidebar_open, |row| {
                        row.child(render_sidebar(&self.app_state, &self.sidebar_scroll, cx))
                    })
                    .child(div().flex_1().min_w_0().h_full().child(workspace)),
            )
            .when_some(job, |root, (id, label)| {
                root.child(
                    div()
                        .absolute()
                        .bottom(px(16.))
                        .left(px(16.))
                        .rounded(theme.radius)
                        .bg(theme.secondary)
                        .p(px(6.))
                        .child(
                            ui::Button::new("cancel-job")
                                .secondary()
                                .small()
                                .label(format!("{label} Cancel"))
                                .on_click(move |_, _, cx| {
                                    cancel.update(cx, |s, cx| s.cancel_generation(&id, cx))
                                }),
                        ),
                )
            })
            .when_some(toast_stack, |root, stack| root.child(stack))
            .when_some(modal_overlay, |root, modal| root.child(modal))
    }
}

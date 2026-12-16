//! Sonora modal overlays: Ctrl+K Quick Switcher, Paste Session Cookie, Import Local Transcript,
//! Transcript Viewer, Move/Rename Module, and Settings (Dark/Light OptionCards, typography, rounding,
//! blur, reduce motion, Panopto host, Hydrogen High model, diagnostics).

use gpui::{
    AnyElement, App, ClipboardItem, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder as _, px, relative,
};
use lectureright_core::storage::{StoredRounding, StoredThemeMode};
use state::{ActiveModal, AppState, QuickSearchAction, ToastKind};
use ui::{
    ActiveTheme as _, Badge, Button, Icon, Input, Modal, OptionCard, Scrollbar, Scroller,
    SonoraTextExt as _, Switch, TabBar, Text, TextInputState,
};

pub struct ModalInputs {
    pub quick_query: Entity<TextInputState>,
    pub cookie_host: Entity<TextInputState>,
    pub cookie_header: Entity<TextInputState>,
    pub import_title: Entity<TextInputState>,
    pub import_module: Entity<TextInputState>,
    pub import_body: Entity<TextInputState>,
    pub module_input: Entity<TextInputState>,
    pub settings_host: Entity<TextInputState>,
    pub settings_model: Entity<TextInputState>,
    pub transcript_scroll: Scrollbar,
}

pub fn render_active_modal(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> Option<AnyElement> {
    let modal = app_state.read(cx).modal.clone();
    match modal {
        ActiveModal::None => None,
        ActiveModal::QuickSwitcher => Some(render_quick_switcher(app_state, inputs, cx)),
        ActiveModal::PasteCookie => Some(render_paste_cookie(app_state, inputs, cx)),
        ActiveModal::ImportTranscript => Some(render_import_transcript(app_state, inputs, cx)),
        ActiveModal::TranscriptViewer => Some(render_transcript_viewer(app_state, inputs, cx)),
        ActiveModal::MoveModule(note_id) => {
            Some(render_move_module(app_state, inputs, note_id, cx))
        }
        ActiveModal::RenameModule(module_id) => {
            Some(render_rename_module(app_state, inputs, module_id, cx))
        }
        ActiveModal::Settings => Some(render_settings_modal(app_state, inputs, cx)),
    }
}

fn render_quick_switcher(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let query = inputs.quick_query.read(cx).value().to_string();
    let hits = app_state.read(cx).quick_search(&query);
    let st_dismiss = app_state.clone();

    let mut results = div().flex().flex_col().gap(px(4.0)).max_h(px(360.0));
    if hits.is_empty() {
        results = results.child(
            div()
                .py(px(16.0))
                .text_center()
                .text_step(Text::Small, theme.font_size)
                .text_color(theme.muted_foreground)
                .child("No matching notes, headings, glossary terms, or commands."),
        );
    } else {
        for (i, hit) in hits.into_iter().enumerate() {
            let st_pick = app_state.clone();
            let action = hit.action.clone();
            results = results.child(
                div()
                    .id(SharedString::from(format!("qs-hit-{i}")))
                    .w_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.table_hover))
                    .on_click(move |_, _, cx| {
                        st_pick.update(cx, |s, cx| {
                            s.close_modal(cx);
                            match action.clone() {
                                QuickSearchAction::OpenNote {
                                    note_id,
                                    section_id,
                                } => s.open_note_at_section(&note_id, section_id, cx),
                                QuickSearchAction::GenerateLecture(lec) => {
                                    s.open_recap_browser(cx);
                                    s.generate_notes_for_lecture(lec, cx);
                                }
                                QuickSearchAction::OpenRecapBrowser => s.open_recap_browser(cx),
                                QuickSearchAction::ToggleTheme => s.toggle_theme(cx),
                                QuickSearchAction::OpenImportTranscript => {
                                    s.open_modal(ActiveModal::ImportTranscript, cx);
                                }
                                QuickSearchAction::OpenSettings => {
                                    s.open_modal(ActiveModal::Settings, cx);
                                }
                                QuickSearchAction::SignInRecap => s.sign_in_with_webview(cx),
                            }
                        });
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_step(Text::Label, theme.font_size)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.foreground)
                                    .child(hit.title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_step(Text::Small, theme.font_size)
                                    .text_color(theme.muted_foreground)
                                    .child(hit.subtitle),
                            ),
                    )
                    .child(Badge::text(hit.badge)),
            );
        }
    }

    Modal::new("quick-switcher-modal", "Quick Switcher")
        .detail("Search modules, notes, headings, glossary terms, cached ReCap lectures, and commands")
        .width(px(580.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(Input::new("qs-input", &inputs.quick_query).icon(Icon::Search))
        .child(results)
        .into_any_element()
}

fn render_paste_cookie(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let st_dismiss = app_state.clone();
    let st_cancel = app_state.clone();
    let st_connect = app_state.clone();
    let host_in = inputs.cookie_host.clone();
    let cookie_in = inputs.cookie_header.clone();

    Modal::new("paste-cookie-modal", "Paste Panopto Session Cookie")
        .detail("Fallback if your SSO login window cannot complete. Copy the Cookie header (containing .ASPXAUTH) from DevTools on recap.cloud.panopto.eu.")
        .width(px(540.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Panopto Hostname"),
                )
                .child(Input::new("cookie-host-in", &inputs.cookie_host)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Cookie Header (e.g. .ASPXAUTH=...; csrfToken=...)"),
                )
                .child(Input::new("cookie-val-in", &inputs.cookie_header)),
        )
        .action(
            Button::new("cookie-cancel")
                .ghost()
                .label("Cancel")
                .on_click(move |_, _, cx| st_cancel.update(cx, |s, cx| s.close_modal(cx))),
        )
        .action(
            Button::new("cookie-submit")
                .primary()
                .label("Connect ReCap")
                .on_click(move |_, _, cx| {
                    let host = host_in.read(cx).value().to_string();
                    let cookie = cookie_in.read(cx).value().to_string();
                    st_connect.update(cx, |s, cx| s.connect_with_cookie(host, cookie, cx));
                }),
        )
        .into_any_element()
}

fn render_import_transcript(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let st_dismiss = app_state.clone();
    let st_cancel = app_state.clone();
    let st_go = app_state.clone();
    let title_in = inputs.import_title.clone();
    let mod_in = inputs.import_module.clone();
    let body_in = inputs.import_body.clone();

    Modal::new("import-transcript-modal", "Import Local Transcript")
        .detail("Paste raw lecture captions (.srt, .vtt, or plain text) to distil study notes with Hydrogen High and sort into a module folder.")
        .width(px(600.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .child("Lecture Title"),
                        )
                        .child(Input::new("imp-title", &inputs.import_title)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .child("Module (e.g. CSC2031 — Security)"),
                        )
                        .child(Input::new("imp-module", &inputs.import_module)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child("Transcript / SRT / WebVTT (Ctrl+V to paste)"),
                )
                .child(Input::new("imp-body", &inputs.import_body).max_h(px(220.0))),
        )
        .action(
            Button::new("imp-cancel")
                .ghost()
                .label("Cancel")
                .on_click(move |_, _, cx| st_cancel.update(cx, |s, cx| s.close_modal(cx))),
        )
        .action(
            Button::new("imp-generate")
                .primary()
                .icon(Icon::Sparkles)
                .label("Generate Notes")
                .on_click(move |_, _, cx| {
                    let title = title_in.read(cx).value().to_string();
                    let module = mod_in.read(cx).value().to_string();
                    let body = body_in.read(cx).value().to_string();
                    st_go.update(cx, |s, cx| {
                        s.generate_notes_from_local_transcript(
                            title,
                            module,
                            body,
                            "pasted-transcript.txt".to_string(),
                            cx,
                        );
                    });
                }),
        )
        .into_any_element()
}

fn render_transcript_viewer(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let st_dismiss = app_state.clone();
    let st_close = app_state.clone();
    let st_copy = app_state.clone();
    let text = app_state
        .read(cx)
        .active_note_transcript
        .clone()
        .unwrap_or_else(|| "No cached transcript for this note.".to_string());
    let text_copy = text.clone();

    Modal::new("transcript-modal", "Cached Lecture Transcript")
        .detail("Cleaned transcript used to distil this study note")
        .width(px(660.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(
            div()
                .h(px(360.0))
                .rounded(theme.radius)
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .child(
                    Scroller::new("transcript-viewer-scroll", &inputs.transcript_scroll)
                        .always_bounce(false)
                        .child(
                            div()
                                .p(px(14.0))
                                .text_size(Text::Small.size(theme.font_size))
                                .line_height(relative(1.55))
                                .text_color(theme.foreground.opacity(0.9))
                                .child(text),
                        ),
                ),
        )
        .action(
            Button::new("tr-copy")
                .secondary()
                .icon(Icon::Copy)
                .label("Copy Transcript")
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text_copy.clone()));
                    st_copy.update(cx, |s, cx| {
                        s.push_toast("Copied transcript", None, ToastKind::Success, cx);
                    });
                }),
        )
        .action(
            Button::new("tr-close")
                .primary()
                .label("Done")
                .on_click(move |_, _, cx| st_close.update(cx, |s, cx| s.close_modal(cx))),
        )
        .into_any_element()
}

fn render_move_module(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    note_id: String,
    cx: &App,
) -> AnyElement {
    let st_dismiss = app_state.clone();
    let st_cancel = app_state.clone();
    let st_save = app_state.clone();
    let mod_in = inputs.module_input.clone();
    let existing_modules = app_state.read(cx).library.modules.clone();

    Modal::new("move-module-modal", "Move Note to Module Folder")
        .detail("Pick an existing module or enter a new module name (e.g. CSC2031 — Security)")
        .width(px(480.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(Input::new("move-mod-input", &inputs.module_input))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .children(existing_modules.into_iter().map(|m| {
                    let st_pick = app_state.clone();
                    let nid = note_id.clone();
                    let name = m.name.clone();
                    Button::new(SharedString::from(format!("pick-mod-{}", m.id)))
                        .secondary()
                        .small()
                        .label(m.name)
                        .on_click(move |_, _, cx| {
                            st_pick.update(cx, |s, cx| s.move_note_to_module(&nid, &name, cx));
                        })
                })),
        )
        .action(
            Button::new("move-cancel")
                .ghost()
                .label("Cancel")
                .on_click(move |_, _, cx| st_cancel.update(cx, |s, cx| s.close_modal(cx))),
        )
        .action(
            Button::new("move-save")
                .primary()
                .label("Move Note")
                .on_click(move |_, _, cx| {
                    let target = mod_in.read(cx).value().to_string();
                    if !target.trim().is_empty() {
                        st_save.update(cx, |s, cx| s.move_note_to_module(&note_id, &target, cx));
                    }
                }),
        )
        .into_any_element()
}

fn render_rename_module(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    module_id: String,
    _cx: &App,
) -> AnyElement {
    let st_dismiss = app_state.clone();
    let st_cancel = app_state.clone();
    let st_save = app_state.clone();
    let mod_in = inputs.module_input.clone();

    Modal::new("rename-module-modal", "Rename Module Folder")
        .detail("Updates the folder name across all notes inside this module")
        .width(px(460.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(Input::new("rename-mod-input", &inputs.module_input))
        .action(
            Button::new("ren-cancel")
                .ghost()
                .label("Cancel")
                .on_click(move |_, _, cx| st_cancel.update(cx, |s, cx| s.close_modal(cx))),
        )
        .action(
            Button::new("ren-save")
                .primary()
                .label("Rename")
                .on_click(move |_, _, cx| {
                    let next = mod_in.read(cx).value().to_string();
                    st_save.update(cx, |s, cx| s.rename_module(&module_id, &next, cx));
                }),
        )
        .into_any_element()
}

fn render_settings_modal(
    app_state: &Entity<AppState>,
    inputs: &ModalInputs,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let settings = app_state.read(cx).settings.clone();
    let diag = app_state.read(cx).diagnostic_text.clone();

    let st_dismiss = app_state.clone();
    let st_dark = app_state.clone();
    let st_light = app_state.clone();
    let st_round = app_state.clone();
    let st_blur = app_state.clone();
    let st_motion = app_state.clone();
    let st_font_dec = app_state.clone();
    let st_font_inc = app_state.clone();
    let st_save = app_state.clone();
    let st_diag = app_state.clone();
    let st_diag_copy = app_state.clone();
    let host_in = inputs.settings_host.clone();
    let model_in = inputs.settings_model.clone();

    let rounding_idx = match settings.rounding {
        StoredRounding::Square => 0,
        StoredRounding::Subtle => 1,
        StoredRounding::Rounded => 2,
        StoredRounding::Round => 3,
    };

    let s_dark = settings.clone();
    let s_light = settings.clone();
    let s_round = settings.clone();
    let s_blur = settings.clone();
    let s_motion = settings.clone();
    let s_dec = settings.clone();
    let s_inc = settings.clone();
    let s_save = settings.clone();

    Modal::new("settings-modal", "Settings")
        .detail("Appearance (Sonora Design System), Panopto ReCap host, and Antigravity model")
        .width(px(580.0))
        .on_dismiss(move |_, cx| st_dismiss.update(cx, |s, cx| s.close_modal(cx)))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(12.0))
                .child(
                    OptionCard::new("opt-dark", "Sonora Dark")
                        .detail("Obsidian #0b0b0b canvas")
                        .selected(settings.theme_mode == StoredThemeMode::Dark)
                        .thumb(
                            div()
                                .w_full()
                                .h(px(36.0))
                                .rounded(px(4.0))
                                .bg(gpui::rgba(0x0b0b0bff))
                                .border_1()
                                .border_color(gpui::rgba(0x50505066))
                                .p(px(6.0))
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .h(px(6.0))
                                        .rounded(px(999.0))
                                        .bg(gpui::rgba(0xfafafaff)),
                                ),
                        )
                        .flex_1()
                        .on_click(move |_, _, cx| {
                            let mut next = s_dark.clone();
                            next.theme_mode = StoredThemeMode::Dark;
                            st_dark.update(cx, |s, cx| s.apply_settings(next, cx));
                        }),
                )
                .child(
                    OptionCard::new("opt-light", "Sonora Light")
                        .detail("Paper #fafafa canvas")
                        .selected(settings.theme_mode == StoredThemeMode::Light)
                        .thumb(
                            div()
                                .w_full()
                                .h(px(36.0))
                                .rounded(px(4.0))
                                .bg(gpui::rgba(0xfafafaff))
                                .border_1()
                                .border_color(gpui::rgba(0x9b9b9b66))
                                .p(px(6.0))
                                .child(
                                    div()
                                        .w(px(56.0))
                                        .h(px(6.0))
                                        .rounded(px(999.0))
                                        .bg(gpui::rgba(0x171717ff)),
                                ),
                        )
                        .flex_1()
                        .on_click(move |_, _, cx| {
                            let mut next = s_light.clone();
                            next.theme_mode = StoredThemeMode::Light;
                            st_light.update(cx, |s, cx| s.apply_settings(next, cx));
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(px(12.0))
                .child(
                    div()
                        .text_step(Text::Label, theme.font_size)
                        .text_color(theme.foreground)
                        .child("Corner Rounding"),
                )
                .child(TabBar::segmented(
                    "settings-rounding",
                    vec![
                        SharedString::from("Square"),
                        SharedString::from("Subtle"),
                        SharedString::from("Rounded"),
                        SharedString::from("Round"),
                    ],
                    rounding_idx,
                    move |idx, _, cx| {
                        let mut next = s_round.clone();
                        next.rounding = match idx {
                            0 => StoredRounding::Square,
                            1 => StoredRounding::Subtle,
                            2 => StoredRounding::Rounded,
                            _ => StoredRounding::Round,
                        };
                        st_round.update(cx, |s, cx| s.apply_settings(next, cx));
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .child(
                    div()
                        .text_step(Text::Label, theme.font_size)
                        .text_color(theme.foreground)
                        .child("Base Font Size"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Button::new("font-dec")
                                .secondary()
                                .small()
                                .label("−")
                                .on_click(move |_, _, cx| {
                                    let mut next = s_dec.clone();
                                    next.font_size = (next.font_size - 1.0).max(12.0);
                                    st_font_dec.update(cx, |s, cx| s.apply_settings(next, cx));
                                }),
                        )
                        .child(
                            div()
                                .min_w(px(42.0))
                                .text_center()
                                .text_step(Text::Label, theme.font_size)
                                .tabular()
                                .child(format!("{}px", settings.font_size.round() as i32)),
                        )
                        .child(
                            Button::new("font-inc")
                                .secondary()
                                .small()
                                .label("+")
                                .on_click(move |_, _, cx| {
                                    let mut next = s_inc.clone();
                                    next.font_size = (next.font_size + 1.0).min(18.0);
                                    st_font_inc.update(cx, |s, cx| s.apply_settings(next, cx));
                                }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .child(
                    div()
                        .text_step(Text::Label, theme.font_size)
                        .text_color(theme.foreground)
                        .child("Frosted Glass Blur"),
                )
                .child(
                    Switch::new("sw-blur", settings.blur_enabled)
                        .name("Toggle frosted glass blur")
                        .on_click(move |_, _, cx| {
                            let mut next = s_blur.clone();
                            next.blur_enabled = !next.blur_enabled;
                            st_blur.update(cx, |s, cx| s.apply_settings(next, cx));
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .child(
                    div()
                        .text_step(Text::Label, theme.font_size)
                        .text_color(theme.foreground)
                        .child("Reduce Motion"),
                )
                .child(
                    Switch::new("sw-motion", settings.reduce_motion)
                        .name("Toggle reduce motion")
                        .on_click(move |_, _, cx| {
                            let mut next = s_motion.clone();
                            next.reduce_motion = !next.reduce_motion;
                            st_motion.update(cx, |s, cx| s.apply_settings(next, cx));
                        }),
                ),
        )
        .child(
            div()
                .pt(px(8.0))
                .border_t_1()
                .border_color(theme.table_row_border)
                .flex()
                .flex_row()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .child("Panopto ReCap Host"),
                        )
                        .child(Input::new("set-host", &inputs.settings_host)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .child("Antigravity (`agy`) Model"),
                        )
                        .child(Input::new("set-model", &inputs.settings_model)),
                ),
        )
        .when_some(diag.clone(), |d, report| {
            let report_copy = report.clone();
            d.child(
                div()
                    .p(px(10.0))
                    .rounded(theme.radius)
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .font_family(theme.mono_font_family)
                            .text_step(Text::Tiny, theme.font_size)
                            .text_color(theme.muted_foreground)
                            .child(report),
                    )
                    .child(
                        Button::new("copy-diag")
                            .ghost()
                            .small()
                            .icon(Icon::Copy)
                            .label("Copy Redacted Diagnostics")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    report_copy.clone(),
                                ));
                                st_diag_copy.update(cx, |s, cx| {
                                    s.push_toast(
                                        "Copied redacted diagnostics",
                                        None,
                                        ToastKind::Success,
                                        cx,
                                    );
                                });
                            }),
                    ),
            )
        })
        .action(
            Button::new("set-diag")
                .outline()
                .label("Test ReCap Connection")
                .on_click(move |_, _, cx| st_diag.update(cx, |s, cx| s.run_diagnostic(cx))),
        )
        .action(
            Button::new("set-save")
                .primary()
                .label("Save & Close")
                .on_click(move |_, _, cx| {
                    let mut next = s_save.clone();
                    let h = host_in.read(cx).value().trim().to_string();
                    let m = model_in.read(cx).value().trim().to_string();
                    if !h.is_empty() {
                        next.panopto_host = h;
                    }
                    if !m.is_empty() {
                        next.agy_model = m;
                    }
                    st_save.update(cx, |s, cx| {
                        s.apply_settings(next, cx);
                        s.close_modal(cx);
                    });
                }),
        )
        .into_any_element()
}

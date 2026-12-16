//! Custom Sonora window title bar (Section 4.3 & Section 6).

use gpui::{
    App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use state::{ActiveModal, AppState, AuthStatus, Route};
use ui::{ActiveTheme as _, Button, ClippedText, Icon, Kbd, SonoraTextExt as _, Text};

pub fn render_title_bar(app_state: &Entity<AppState>, cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let st = app_state.read(cx);

    let breadcrumb = match &st.active_route {
        Route::RecapBrowser => "Panopto ReCap Lectures".to_string(),
        Route::NoteReader(_) => st
            .active_note
            .as_ref()
            .map(|n| format!("{} / {}", n.module_name, n.title))
            .unwrap_or_else(|| "Study Notes".to_string()),
    };

    let (status_label, status_color) = match &st.auth {
        AuthStatus::SignedIn { host } => (host.clone(), theme.status_success),
        AuthStatus::SigningIn => ("Signing in…".to_string(), theme.status_warning),
        AuthStatus::SignedOut => ("Sign in to ReCap".to_string(), theme.muted_foreground),
    };
    let is_signed_in = matches!(st.auth, AuthStatus::SignedIn { .. });
    let is_dark = theme.mode.is_dark();

    let st_sidebar = app_state.clone();
    let st_quick = app_state.clone();
    let st_auth = app_state.clone();
    let st_theme = app_state.clone();
    let st_settings = app_state.clone();

    div()
        .w_full()
        .h(theme.metrics.title_bar)
        .px(px(12.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .bg(theme.sidebar)
        .border_b_1()
        .border_color(theme.title_bar_border)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .flex_1()
                .child(
                    Button::new("tb-sidebar")
                        .ghost()
                        .small()
                        .icon(Icon::Sidebar)
                        .selected(st.sidebar_open)
                        .aria_label_text("Toggle sidebar")
                        .on_click(move |_, _, cx| {
                            st_sidebar.update(cx, |s, cx| s.toggle_sidebar(cx));
                        }),
                )
                .child(
                    div()
                        .text_step(Text::Label, theme.font_size)
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child("LectureRight"),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground.opacity(0.5))
                        .child("/"),
                )
                .child(
                    ClippedText::new("tb-breadcrumb", breadcrumb)
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground),
                ),
        )
        .child(
            div()
                .id("tb-quick-search")
                .w(px(260.0))
                .h(theme.metrics.control_small)
                .px(px(10.0))
                .rounded(theme.radius)
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(theme.secondary_hover))
                .on_click(move |_, _, cx| {
                    st_quick.update(cx, |s, cx| s.open_modal(ActiveModal::QuickSwitcher, cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child(Icon::Search.glyph())
                        .child("Search notes & commands…"),
                )
                .child(Kbd::new("secondary-k")),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    Button::new("tb-recap-status")
                        .secondary()
                        .small()
                        .status(status_color)
                        .label(status_label)
                        .on_click(move |_, _, cx| {
                            st_auth.update(cx, |s, cx| {
                                if is_signed_in {
                                    s.open_recap_browser(cx);
                                } else {
                                    s.sign_in_with_webview(cx);
                                }
                            });
                        }),
                )
                .child(
                    Button::new("tb-theme")
                        .ghost()
                        .small()
                        .icon(if is_dark { Icon::Sun } else { Icon::Moon })
                        .aria_label_text("Toggle theme")
                        .on_click(move |_, _, cx| {
                            st_theme.update(cx, |s, cx| s.toggle_theme(cx));
                        }),
                )
                .child(
                    Button::new("tb-settings")
                        .ghost()
                        .small()
                        .icon(Icon::Settings)
                        .aria_label_text("Open settings")
                        .on_click(move |_, _, cx| {
                            st_settings.update(cx, |s, cx| {
                                s.open_modal(ActiveModal::Settings, cx);
                            });
                        }),
                ),
        )
}

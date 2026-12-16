//! Custom Sonora window title bar (Section 4.3 & Section 6).

use gpui::{
    App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use state::{ActiveModal, AppState};
use ui::{ActiveTheme as _, Button, Icon, Kbd, SonoraTextExt as _, Text};

pub fn render_title_bar(app_state: &Entity<AppState>, cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let st = app_state.read(cx);


    let st_sidebar = app_state.clone();
    let st_quick = app_state.clone();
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
                .overflow_hidden()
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
                        .truncate()
                        .child("LectureRight"),
                ),
        )
        .child(
            div()
                .id("tb-quick-search")
                .min_w_0()
                .overflow_hidden()
                .w(gpui::relative(0.46))
                .max_w(px(640.0))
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
                        .min_w_0()
                        .gap(px(6.0))
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child(Icon::Search.glyph())
                        .child(div().min_w_0().truncate().child("Search notes & commands…")),
                )
                .child(Kbd::new("secondary-k")),
        )
        .child(
            div()
                .flex_1()
                .justify_end()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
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

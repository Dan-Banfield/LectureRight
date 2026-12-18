//! Sonora-styled GPUI views for LectureRight (`crates/views`).

mod agent_settings;
pub mod modals;
pub mod reader;
pub mod recap_browser;
pub mod shell;
pub mod sidebar;
pub mod title_bar;

pub use shell::LectureRightShell;

fn completion_button(
    state: &gpui::Entity<state::AppState>,
    key: String,
    cx: &gpui::App,
) -> ui::Button {
    let completed = state.read(cx).library.completed.contains(&key);
    let state = state.clone();
    let button = ui::Button::new(gpui::SharedString::from(format!("complete-{key}")))
        .small()
        .outline()
        .selected(completed)
        .on_click(move |_, _, cx| {
            state.update(cx, |st, cx| st.set_completed(&key, !completed, cx));
        });
    if completed {
        button
            .icon(ui::Icon::Check)
            .label("Completed")
            .aria_label_text("Mark unread")
    } else {
        button.label("Mark read")
    }
}

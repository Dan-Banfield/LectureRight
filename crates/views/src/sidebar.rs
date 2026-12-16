//! Recessed Sonora left sidebar (`Panel`) with ReCap Browser entry + collapsible Module Folder tree.

use gpui::{
    App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};
use state::{ActiveModal, AppState, Route};
use ui::{
    ActiveTheme as _, Badge, Button, ClippedText, Icon, Panel, Scrollbar, Scroller, Side,
    SonoraTextExt as _, Text,
};

pub fn render_sidebar(
    app_state: &Entity<AppState>,
    sidebar_scroll: &Scrollbar,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let st = app_state.read(cx);
    let width = px(st.sidebar_width);
    let active_route = st.active_route.clone();
    let library = st.library.clone();
    let collapsed = st.collapsed_modules.clone();
    let lecture_count = st.recap_lectures.len();

    let st_recap = app_state.clone();
    let st_import = app_state.clone();

    let mut module_list = div()
        .w_full()
        .px(px(10.0))
        .py(px(10.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .px(px(8.0))
                        .pb(px(2.0))
                        .text_step(Text::Tiny, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child("PANOPTO RECAP"),
                )
                .child(
                    Button::new("sb-recap-all")
                        .ghost()
                        .icon(Icon::BookOpen)
                        .label("All Lectures")
                        .when(lecture_count > 0, |b| {
                            b.trailing(format!("{lecture_count}"))
                        })
                        .selected(active_route == Route::RecapBrowser)
                        .w_full()
                        .justify_start()
                        .on_click(move |_, _, cx| {
                            st_recap.update(cx, |s, cx| s.open_recap_browser(cx));
                        }),
                )
                .child(
                    Button::new("sb-import")
                        .ghost()
                        .icon(Icon::Upload)
                        .label("Import Transcript")
                        .w_full()
                        .justify_start()
                        .on_click(move |_, _, cx| {
                            st_import.update(cx, |s, cx| {
                                s.open_modal(ActiveModal::ImportTranscript, cx);
                            });
                        }),
                ),
        );

    let mut folders_section = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .px(px(8.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_step(Text::Tiny, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child("MODULE FOLDERS"),
                )
                .child(Badge::text(format!("{}", library.notes.len()))),
        );

    if library.modules.is_empty() {
        folders_section = folders_section.child(
            div()
                .px(px(10.0))
                .py(px(12.0))
                .rounded(theme.radius)
                .bg(theme.secondary.opacity(0.6))
                .border_1()
                .border_color(theme.border)
                .text_step(Text::Small, theme.font_size)
                .text_color(theme.muted_foreground)
                .child("Generated notes are sorted automatically into module folders here."),
        );
    } else {
        for module in &library.modules {
            let notes = library.notes_for_module(&module.id);
            let is_collapsed = collapsed.contains(&module.id);
            let mod_id_toggle = module.id.clone();
            let mod_id_rename = module.id.clone();
            let st_toggle = app_state.clone();
            let st_rename = app_state.clone();

            let folder_header = div()
                .id(SharedString::from(format!("sb-mod-{}", module.id)))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(theme.radius)
                .cursor_pointer()
                .hover(|s| s.bg(theme.table_hover))
                .on_click(move |_, _, cx| {
                    st_toggle.update(cx, |s, cx| s.toggle_module_collapsed(&mod_id_toggle, cx));
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_color(theme.muted_foreground)
                                .text_size(px(12.0))
                                .child(if is_collapsed {
                                    Icon::Folder.glyph()
                                } else {
                                    Icon::FolderOpen.glyph()
                                }),
                        )
                        .child(
                            ClippedText::new(
                                SharedString::from(format!("sb-mod-name-{}", module.id)),
                                module.name.clone(),
                            )
                            .text_step(Text::Label, theme.font_size)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id(SharedString::from(format!("sb-mod-ren-{}", module.id)))
                                .px(px(4.0))
                                .rounded(px(4.0))
                                .text_step(Text::Tiny, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    st_rename.update(cx, |s, cx| {
                                        s.open_modal(
                                            ActiveModal::RenameModule(mod_id_rename.clone()),
                                            cx,
                                        );
                                    });
                                })
                                .child("⋯"),
                        )
                        .child(Badge::text(format!("{}", notes.len()))),
                );

            let mut mod_group = div().flex().flex_col().gap(px(2.0)).child(folder_header);

            if !is_collapsed {
                let mut note_rows = div().pl(px(14.0)).flex().flex_col().gap(px(2.0));
                for note in notes {
                    let is_active = active_route == Route::NoteReader(note.id.clone());
                    let note_id = note.id.clone();
                    let st_open = app_state.clone();
                    note_rows = note_rows.child(
                        div()
                            .id(SharedString::from(format!("sb-note-{}", note.id)))
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(theme.radius)
                            .cursor_pointer()
                            .when(is_active, |d| d.bg(theme.sidebar_accent))
                            .when(!is_active, |d| d.hover(|s| s.bg(theme.table_hover)))
                            .on_click(move |_, _, cx| {
                                st_open.update(cx, |s, cx| s.open_note(&note_id, cx));
                            })
                            .child(
                                ClippedText::new(
                                    SharedString::from(format!("sb-note-title-{}", note.id)),
                                    note.title.clone(),
                                )
                                .text_step(Text::Small, theme.font_size)
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_active {
                                    theme.foreground
                                } else {
                                    theme.foreground.opacity(0.88)
                                }),
                            )
                            .when_some(note.lecture_date.clone(), |d, date| {
                                d.child(
                                    div()
                                        .text_step(Text::Tiny, theme.font_size)
                                        .text_color(theme.muted_foreground)
                                        .tabular()
                                        .child(date),
                                )
                            }),
                    );
                }
                mod_group = mod_group.child(note_rows);
            }

            folders_section = folders_section.child(mod_group);
        }
    }

    module_list = module_list.child(folders_section);

    Panel::new("main-sidebar", Side::Left, width).child(
        Scroller::new("sidebar-scroller", sidebar_scroll)
            .always_bounce(true)
            .child(module_list),
    )
}

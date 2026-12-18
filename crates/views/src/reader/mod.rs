pub mod blocks;
pub mod code;
pub mod diagram;
pub mod math;

use gpui::{
    App, ClipboardItem, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};
use lectureright_core::note::to_markdown;
use state::{ActiveModal, AppState, ToastKind};
use ui::{
    ActiveTheme as _, Button, ClippedText, Glass as _, Icon, Room, Scrollbar, Scroller,
    SonoraTextExt as _, Text,
};

use self::blocks::{render_block, render_glossary, render_hero, render_self_check};

/// Custom Pure-GPUI Study Note Reader workspace with sticky `.bar_surface(cx)` actions,
/// elastic `Scroller`, and responsive sticky Table of Contents (`Room::Wide+`).
pub fn render_note_reader(
    app_state: &Entity<AppState>,
    reader_scroll: &Scrollbar,
    content_width: Pixels,
    reader_mode: bool,
    toggle: Button,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let st = app_state.read(cx);
    let Some(note) = st.active_note.as_ref() else {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme.muted_foreground)
            .child("Select a study note from the sidebar or generate one from Panopto ReCap.");
    };
    let revealed = st.revealed_answers.clone();
    let has_transcript = st.active_note_transcript.is_some();
    let note_id = note.id.clone();

    let state_md = app_state.clone();
    let state_tr = app_state.clone();
    let state_move = app_state.clone();
    let state_regen = app_state.clone();
    let state_del = app_state.clone();
    let note_id_move = note_id.clone();
    let note_id_del = note_id.clone();

    let mut toggle = Some(toggle);
    let header_bar = div()
        .w_full()
        .h(px(46.0))
        .flex_none()
        .pl(px(20.0))
        .pr(px(12.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .bar_surface(cx)
        .when(
            st.library
                .notes
                .iter()
                .any(|n| n.id == note_id && st.library.completed.contains(&n.completion_key())),
            |bar| bar.bg(theme.status_success.opacity(0.12)),
        )
        .border_b_1()
        .border_color(theme.title_bar_border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .child(
                    ClippedText::new("reader-bar-title", note.title.clone())
                        .text_step(Text::Label, theme.font_size)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .when(!reader_mode, |bar| {
                    bar.children(toggle.take().map(Button::ghost))
                })
                .when_some(
                    st.library.notes.iter().find(|n| n.id == note_id),
                    |bar, summary| {
                        bar.child(
                            crate::completion_button(app_state, summary.completion_key(), cx)
                                .ghost()
                                .selected(false),
                        )
                    },
                )
                .child(
                    Button::new("reader-copy-md")
                        .ghost()
                        .small()
                        .icon(Icon::Copy)
                        .label("Markdown")
                        .on_click(move |_, _, cx| {
                            let Some(current) = state_md.read(cx).active_note.as_ref() else {
                                return;
                            };
                            let md = to_markdown(current);
                            cx.write_to_clipboard(ClipboardItem::new_string(md));
                            state_md.update(cx, |st, cx| {
                                st.push_toast(
                                    "Copied full note as Markdown",
                                    None,
                                    ToastKind::Success,
                                    cx,
                                );
                            });
                        }),
                )
                .when(has_transcript, |d| {
                    d.child(
                        Button::new("reader-transcript")
                            .ghost()
                            .small()
                            .icon(Icon::FileText)
                            .label("Transcript")
                            .on_click(move |_, _, cx| {
                                state_tr.update(cx, |st, cx| {
                                    st.open_modal(ActiveModal::TranscriptViewer, cx);
                                });
                            }),
                    )
                })
                .child(
                    Button::new("reader-move")
                        .ghost()
                        .small()
                        .icon(Icon::MoveFolder)
                        .label("Move")
                        .on_click(move |_, _, cx| {
                            state_move.update(cx, |st, cx| {
                                st.open_modal(ActiveModal::MoveModule(note_id_move.clone()), cx);
                            });
                        }),
                )
                .when(st.can_regenerate(), |d| {
                    d.child(
                        Button::new("reader-regen")
                            .disabled(st.generation.is_some())
                            .ghost()
                            .small()
                            .icon(Icon::Refresh)
                            .aria_label_text("Regenerate notes with selected agent")
                            .on_click(move |_, _, cx| {
                                state_regen.update(cx, |st, cx| st.regenerate_active_note(cx));
                            }),
                    )
                })
                .child(
                    Button::new("reader-delete")
                        .ghost()
                        .small()
                        .icon(Icon::Trash)
                        .aria_label_text("Delete note")
                        .on_click(move |_, _, cx| {
                            state_del.update(cx, |st, cx| {
                                st.open_modal(ActiveModal::Delete(note_id_del.clone()), cx)
                            });
                        }),
                ),
        );

    // Reading body column
    let target = st.active_section_target.clone();
    let epoch = st.reader_epoch;
    let pending = app_state.clone();
    let bar = reader_scroll.clone();
    let count = note.sections.len();
    let has_glossary = !reader_mode && !note.glossary.is_empty();
    let show_outline =
        reader_mode || (Room::of(content_width).at_least(Room::Wide) && !note.sections.is_empty());
    let outline_width = if reader_mode { 320.0 } else { 210.0 };
    let article_width =
        (f32::from(content_width) - if show_outline { outline_width } else { 0.0 }).min(780.0);
    let block_width = (article_width - 56.0).max(0.0);
    let target_idx = target.as_deref().and_then(|id| match id {
        "glossary" if has_glossary => Some(count + 1),
        "self-check" => Some(count + 1 + usize::from(has_glossary)),
        _ => note.sections.iter().position(|s| s.id == id).map(|i| i + 1),
    });
    let mut article = div()
        .when(target.is_some(), |article| {
            article.on_children_prepainted(move |bounds, window, _| {
                let Some(ref id) = target else { return };
                // Relative to the hero, so current scroll and window origin cancel out.
                let y = target_idx
                    .and_then(|i| bounds.get(i))
                    .map(|b| b.origin.y - bounds[0].origin.y);
                let bar = bar.clone();
                let state = pending.clone();
                let id = id.clone();
                window.on_next_frame(move |_, cx| {
                    state.update(cx, |s, cx| {
                        if s.reader_epoch == epoch && s.active_section_target.as_ref() == Some(&id)
                        {
                            s.active_section_target = None;
                            if let Some(y) = y {
                                bar.scroll_to_y(y);
                            }
                            cx.notify();
                        }
                    });
                });
            })
        })
        .w_full()
        .max_w(px(780.0))
        .mx_auto()
        .px(px(28.0))
        .py(px(28.0))
        .flex()
        .flex_col()
        .gap(px(26.0))
        .child(render_hero(note, cx));

    for (sec_idx, section) in note.sections.iter().enumerate() {
        let mut sec_el = div().w_full().flex().flex_col().gap(px(14.0)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .pb(px(6.0))
                .border_b_1()
                .border_color(theme.table_row_border)
                .child(
                    div()
                        .text_size(Text::Title.size(theme.font_size))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child(section.heading.clone()),
                )
                .when_some(section.summary.clone(), |d, summary| {
                    d.child(
                        div()
                            .text_step(Text::Small, theme.font_size)
                            .text_color(theme.muted_foreground)
                            .child(summary),
                    )
                }),
        );

        for (blk_idx, block) in section.blocks.iter().enumerate() {
            let key = format!("{}-{sec_idx}-{blk_idx}", note.id);
            sec_el = sec_el.child(render_block(&key, block, block_width, app_state, cx));
        }

        article = article.child(sec_el);
    }

    if !reader_mode && !note.glossary.is_empty() {
        article = article.child(render_glossary(&note.glossary, cx));
    }

    if !note.self_check.is_empty() {
        article = article.child(render_self_check(
            &note.self_check,
            &revealed,
            app_state,
            cx,
        ));
    }

    // Bottom breathing room
    article = article.child(div().h(px(64.0)));

    let outline_rail = show_outline.then(|| {
        let mut items = Vec::new();
        for (i, sec) in note.sections.iter().enumerate() {
            let state = app_state.clone();
            let target = sec.id.clone();
            items.push(
                div()
                    .id(SharedString::from(format!("toc-{i}-{}", sec.id)))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(theme.radius)
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.table_hover).text_color(theme.foreground))
                    .on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| {
                            s.active_section_target = Some(target.clone());
                            cx.notify();
                        });
                    })
                    .child(ClippedText::new(
                        SharedString::from(format!("toc-txt-{i}")),
                        sec.heading.clone(),
                    )),
            );
        }
        if !reader_mode && !note.glossary.is_empty() {
            let state = app_state.clone();
            let target = String::from("glossary");
            items.push(
                div()
                    .id("toc-glossary")
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(theme.radius)
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.table_hover).text_color(theme.foreground))
                    .on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| {
                            s.active_section_target = Some(target.clone());
                            cx.notify();
                        });
                    })
                    .child("Glossary & Key Terms"),
            );
        }
        if !note.self_check.is_empty() {
            let state = app_state.clone();
            let target = String::from("self-check");
            items.push(
                div()
                    .id("toc-self-check")
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(theme.radius)
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.table_hover).text_color(theme.foreground))
                    .on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| {
                            s.active_section_target = Some(target.clone());
                            cx.notify();
                        });
                    })
                    .child("Self-Check Recall"),
            );
        }

        div()
            .w(px(outline_width))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(theme.sidebar_border)
            .px(px(12.0))
            .py(px(20.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(toggle.take().map(|button| {
                div()
                    .flex_none()
                    .px(px(8.0))
                    .pb(px(12.0))
                    .child(button.large())
            }))
            .child(
                div()
                    .id(SharedString::from(format!("outline-{}", note.id)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .px(px(8.0))
                            .pb(px(6.0))
                            .text_step(Text::Tiny, theme.font_size)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child("ON THIS LECTURE"),
                    )
                    .children(items)
                    .when(reader_mode && !note.glossary.is_empty(), |rail| {
                        rail.child(render_glossary(&note.glossary, cx))
                    }),
            )
    });

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .when(!reader_mode, |d| d.child(header_bar))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_row()
                .child(
                    div().flex_1().min_w_0().h_full().child(
                        Scroller::new("note-reader-scroller", reader_scroll)
                            .always_bounce(true)
                            .child(article),
                    ),
                )
                .when_some(outline_rail, |row, rail| row.child(rail)),
        )
}

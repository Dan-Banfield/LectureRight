//! Rich block renderers for the custom StudyNote Reader:
//! Hero + TL;DR + Key Takeaways, Headings, StyledText Paragraphs & BulletLists,
//! Semantic Callouts, Tables, Timelines, Glossary, and Collapsible Self-Check Q&A.

use std::collections::HashSet;
use std::ops::Range;

use gpui::{
    AnyElement, App, Entity, FontStyle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, div,
    prelude::FluentBuilder as _, px, relative,
};
use lectureright_core::note::{
    CalloutKind, CheckQuestion, GlossaryTerm, InlineSpan, ListItem, NoteBlock, StudyNote,
    TimelineStep, render_inline_math,
};
use state::AppState;
use ui::{
    ActiveTheme as _, Badge, Icon, LEADING, READING_LEADING, SonoraTextExt as _, Text, Theme,
};

use crate::reader::code::render_code_block;
use crate::reader::diagram::render_diagram_block;
use crate::reader::math::render_math_block;

pub fn render_hero(note: &StudyNote, cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let minutes = lectureright_core::note::reading_minutes(note);
    let timing = match note.duration_minutes {
        Some(duration) => format!("{duration} min lecture · {minutes} min read"),
        None => format!("{minutes} min read"),
    };

    div()
        .when(note.partial_coverage, |hero| {
            hero.child(div().text_color(theme.status_warning)
                .child("Partial coverage · The AI received only part of the lecture. Open Transcript for the full text."))
        })
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .pb(px(18.0))
        .border_b_1()
        .border_color(theme.table_row_border)
        .child(
            div()
                .text_step(Text::Small, theme.font_size)
                .text_color(theme.muted_foreground)
                .tabular()
                .child(timing),
        )
        .child(
            div()
                .text_size(Text::Display.size(theme.font_size))
                .line_height(relative(1.16))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.foreground)
                .child(note.title.clone()),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(theme.radius)
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_step(Text::Tiny, theme.font_size)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child("TL;DR"),
                        )
                        .child(
                            div()
                                .text_size(Text::Body.size(theme.font_size))
                                .line_height(relative(READING_LEADING))
                                .text_color(theme.foreground)
                                .child(note.tldr.clone()),
                        ),
                )
                .when(!note.key_takeaways.is_empty(), |d| {
                    d.child(
                        div()
                            .pt(px(10.0))
                            .border_t_1()
                            .border_color(theme.table_row_border)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_step(Text::Tiny, theme.font_size)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.muted_foreground)
                                    .child("KEY TAKEAWAYS"),
                            )
                            .children(note.key_takeaways.iter().map(|item| {
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_none()
                                            .mt(px(2.0))
                                            .text_color(theme.status_success)
                                            .text_size(px(12.0))
                                            .child("✦"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(Text::Label.size(theme.font_size))
                                            .min_w_0()
                                            .whitespace_normal()
                                            .line_height(relative(1.5))
                                            .text_color(theme.foreground)
                                            .child(item.clone()),
                                    )
                            })),
                    )
                }),
        )
}

pub fn render_block(
    block_key: &str,
    block: &NoteBlock,
    available_width: f32,
    app_state: &Entity<AppState>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme().clone();
    match block {
        NoteBlock::Heading { level, text, .. } => {
            let step = if *level <= 2 {
                Text::Large
            } else {
                Text::Heading
            };
            div()
                .pt(px(if *level <= 2 { 10.0 } else { 4.0 }))
                .text_size(step.size(theme.font_size))
                .line_height(relative(1.25))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(text.clone())
                .into_any_element()
        }

        NoteBlock::Paragraph { spans } => div()
            .w_full()
            .text_size(Text::Body.size(theme.font_size))
            .line_height(relative(READING_LEADING))
            .text_color(theme.foreground.opacity(0.93))
            .child(render_inline_spans(spans, &theme))
            .into_any_element(),

        NoteBlock::BulletList { ordered, items } => div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .pl(px(4.0))
            .children(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| render_list_item(item, *ordered, i, &theme)),
            )
            .into_any_element(),

        NoteBlock::Callout {
            kind,
            title,
            body,
            bullets,
        } => render_callout(*kind, title, body, bullets, &theme).into_any_element(),

        NoteBlock::CodeBlock {
            language,
            caption,
            code,
        } => render_code_block(block_key, language, caption.as_deref(), code, app_state, cx)
            .into_any_element(),

        NoteBlock::MathBlock {
            latex,
            label,
            explanation,
        } => render_math_block(
            block_key,
            latex,
            label.as_deref(),
            explanation.as_deref(),
            app_state,
            cx,
        )
        .into_any_element(),

        NoteBlock::Diagram {
            title,
            caption,
            kind,
            direction,
            nodes,
            edges,
        } => render_diagram_block(
            block_key,
            (title.as_deref(), caption.as_deref()),
            *kind,
            *direction,
            (nodes, edges),
            available_width,
            cx,
        )
        .into_any_element(),

        NoteBlock::Table {
            caption,
            headers,
            rows,
        } => render_table(caption.as_deref(), headers, rows, &theme).into_any_element(),

        NoteBlock::Timeline { title, steps } => {
            render_timeline(title.as_deref(), steps, &theme).into_any_element()
        }
    }
}

fn render_list_item(item: &ListItem, ordered: bool, index: usize, theme: &Theme) -> AnyElement {
    let marker = if ordered {
        format!("{}.", index + 1)
    } else {
        "•".to_string()
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(18.0))
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .text_size(Text::Body.size(theme.font_size))
                        .tabular()
                        .child(marker),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(Text::Body.size(theme.font_size))
                        .line_height(relative(READING_LEADING))
                        .text_color(theme.foreground.opacity(0.93))
                        .child(render_inline_spans(&item.spans, theme)),
                ),
        )
        .when(!item.children.is_empty(), |d| {
            d.child(
                div().pl(px(24.0)).flex().flex_col().gap(px(4.0)).children(
                    item.children
                        .iter()
                        .enumerate()
                        .map(|(ci, sub)| render_list_item(sub, false, ci, theme)),
                ),
            )
        })
        .into_any_element()
}

/// Convert `InlineSpan` slices into native GPUI `StyledText` with rich highlights
/// (tinted monospace `Code`, Unicode mathematical `Math`, `Highlight`, `Bold`, `Italic`).
pub fn render_inline_spans(spans: &[InlineSpan], theme: &Theme) -> StyledText {
    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    for span in spans {
        let start = text.len();
        match span {
            InlineSpan::Text(s) => text.push_str(s),
            InlineSpan::Bold(s) => {
                text.push_str(s);
                let mut st = HighlightStyle::color(theme.foreground);
                st.font_weight = Some(FontWeight::SEMIBOLD);
                highlights.push((start..text.len(), st));
            }
            InlineSpan::Italic(s) => {
                text.push_str(s);
                let st = HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                };
                highlights.push((start..text.len(), st));
            }
            InlineSpan::Code(s) => {
                text.push(' ');
                text.push_str(s);
                text.push(' ');
                let mut st = HighlightStyle::color(theme.foreground);
                st.background_color = Some(theme.muted);
                highlights.push((start..text.len(), st));
            }
            InlineSpan::Math(latex) => {
                let rendered = render_inline_math(latex);
                text.push_str(&rendered);
                let mut st = HighlightStyle::color(theme.foreground);
                st.font_weight = Some(FontWeight::MEDIUM);
                st.background_color = Some(theme.secondary_hover.opacity(0.45));
                highlights.push((start..text.len(), st));
            }
            InlineSpan::Highlight(s) => {
                text.push_str(s);
                let mut st = HighlightStyle::color(theme.foreground);
                st.background_color = Some(theme.status_warning.opacity(0.22));
                st.font_weight = Some(FontWeight::MEDIUM);
                highlights.push((start..text.len(), st));
            }
        }
    }

    StyledText::new(text).with_highlights(highlights)
}

fn render_callout(
    kind: CalloutKind,
    title: &str,
    body: &[InlineSpan],
    bullets: &[Vec<InlineSpan>],
    theme: &Theme,
) -> impl IntoElement {
    let (accent, icon) = match kind {
        CalloutKind::Info => (theme.status_info, Icon::Info),
        CalloutKind::YouShouldKnow => (theme.status_warning, Icon::Lightbulb),
        CalloutKind::ExamTip => (theme.status_success, Icon::GraduationCap),
        CalloutKind::Warning => (theme.status_error, Icon::AlertTriangle),
        CalloutKind::Definition => (theme.foreground, Icon::Bookmark),
        CalloutKind::Example => (theme.muted_foreground, Icon::Sparkles),
    };
    let icon_size = px(18.0);
    let title_size = Text::Label.size(theme.font_size);
    let header_line_height = (title_size * LEADING).round().max(icon_size);

    div()
        .w_full()
        .flex()
        .flex_row()
        .rounded(theme.radius)
        .bg(accent.opacity(if theme.mode.is_dark() { 0.08 } else { 0.07 }))
        .border_1()
        .border_color(accent.opacity(0.28))
        .overflow_hidden()
        .child(div().w(px(3.0)).flex_shrink_0().bg(accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(14.0))
                .py(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(7.0))
                        .child(
                            div()
                                .w(icon_size)
                                .h(icon_size)
                                .mt((header_line_height - icon_size) * 0.5)
                                .flex_none()
                                .rounded(px(999.0))
                                .bg(accent.opacity(0.18))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(accent)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .child(icon.glyph()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_step(Text::Tiny, theme.font_size)
                                .line_height(header_line_height)
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child(kind.badge_label()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_step(Text::Label, theme.font_size)
                                .line_height(header_line_height)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(title.to_string()),
                        ),
                )
                .when(!body.is_empty(), |d| {
                    d.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .text_size(Text::Label.size(theme.font_size))
                            .line_height(relative(READING_LEADING))
                            .text_color(theme.foreground.opacity(0.92))
                            .child(render_inline_spans(body, theme)),
                    )
                })
                .when(!bullets.is_empty(), |d| {
                    d.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(bullets.iter().map(|b| {
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap(px(8.0))
                                    .child(div().flex_none().text_color(accent).child("•"))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .whitespace_normal()
                                            .text_size(Text::Label.size(theme.font_size))
                                            .line_height(relative(1.5))
                                            .text_color(theme.foreground.opacity(0.92))
                                            .child(render_inline_spans(b, theme)),
                                    )
                            })),
                    )
                }),
        )
}

fn render_table(
    caption: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
    theme: &Theme,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when_some(caption, |d, cap| {
            d.child(
                div()
                    .text_step(Text::Small, theme.font_size)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(cap.to_string()),
            )
        })
        .child(
            div()
                .w_full()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(!headers.is_empty(), |d| {
                    d.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .bg(theme.table_head)
                            .border_b_1()
                            .border_color(theme.table_row_border)
                            .children(headers.iter().map(|h| {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .text_step(Text::Small, theme.font_size)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.table_head_foreground)
                                    .child(h.clone())
                            })),
                    )
                })
                .children(rows.iter().enumerate().map(|(r_idx, row)| {
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .when(r_idx + 1 < rows.len(), |d| {
                            d.border_b_1().border_color(theme.table_row_border)
                        })
                        .hover(|s| s.bg(theme.table_hover))
                        .children(row.iter().map(|cell| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(12.0))
                                .py(px(9.0))
                                .text_step(Text::Label, theme.font_size)
                                .text_color(theme.foreground)
                                .tabular()
                                .child(cell.clone())
                        }))
                })),
        )
}

fn render_timeline(title: Option<&str>, steps: &[TimelineStep], theme: &Theme) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(theme.radius)
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .when_some(title, |d, t| {
            d.child(
                div()
                    .text_step(Text::Label, theme.font_size)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(t.to_string()),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .children(steps.iter().enumerate().map(|(idx, step)| {
                    let is_last = idx + 1 == steps.len();
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(22.0))
                                        .h(px(22.0))
                                        .rounded(px(999.0))
                                        .bg(theme.primary)
                                        .text_color(theme.primary_foreground)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_step(Text::Tiny, theme.font_size)
                                        .font_weight(FontWeight::BOLD)
                                        .tabular()
                                        .child(format!("{}", idx + 1)),
                                )
                                .when(!is_last, |col| {
                                    col.child(
                                        div()
                                            .w(px(1.5))
                                            .flex_1()
                                            .min_h(px(16.0))
                                            .my(px(3.0))
                                            .bg(theme.border),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pb(px(if is_last { 0.0 } else { 14.0 }))
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_step(Text::Label, theme.font_size)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(step.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(Text::Label.size(theme.font_size))
                                        .line_height(relative(1.5))
                                        .text_color(theme.muted_foreground)
                                        .child(step.detail.clone()),
                                ),
                        )
                })),
        )
}

pub fn render_glossary(terms: &[GlossaryTerm], cx: &App) -> impl IntoElement {
    let theme = cx.theme().clone();
    div()
        .w_full()
        .pt(px(18.0))
        .border_t_1()
        .border_color(theme.table_row_border)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_step(Text::Large, theme.font_size)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child("Glossary & Key Terms"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(10.0))
                .children(terms.iter().map(|term| {
                    div()
                        .flex_1()
                        .flex_basis(px(280.0))
                        .min_w_0()
                        .max_w_full()
                        .p(px(12.0))
                        .rounded(theme.radius)
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_step(Text::Label, theme.font_size)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(term.term.clone()),
                        )
                        .child(
                            div()
                                .text_size(Text::Small.size(theme.font_size))
                                .line_height(relative(1.48))
                                .text_color(theme.muted_foreground)
                                .child(term.definition.clone()),
                        )
                })),
        )
}

pub fn render_self_check(
    questions: &[CheckQuestion],
    revealed: &HashSet<usize>,
    app_state: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    div()
        .w_full()
        .pt(px(18.0))
        .border_t_1()
        .border_color(theme.table_row_border)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_step(Text::Large, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child("Self-Check Recall"),
                )
                .child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child("Click a card to reveal the answer"),
                ),
        )
        .children(questions.iter().enumerate().map(|(idx, q)| {
            let is_open = revealed.contains(&idx);
            let state_toggle = app_state.clone();
            div()
                .id(SharedString::from(format!("self-check-{idx}")))
                .w_full()
                .p(px(14.0))
                .rounded(theme.radius)
                .bg(theme.secondary)
                .border_1()
                .border_color(if is_open {
                    theme.status_success.opacity(0.45)
                } else {
                    theme.border
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.table_hover))
                .on_click(move |_, _, cx| {
                    state_toggle.update(cx, |st, cx| st.toggle_self_check(idx, cx));
                })
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .w_full()
                        .min_w_0()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_step(Text::Body, theme.font_size)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(format!("Q{}. {}", idx + 1, q.question)),
                        )
                        .child(Badge::text(if is_open { "Hide" } else { "Reveal" }).flex_none()),
                )
                .when(is_open, |d| {
                    d.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .pt(px(8.0))
                            .border_t_1()
                            .border_color(theme.table_row_border)
                            .text_size(Text::Label.size(theme.font_size))
                            .line_height(relative(READING_LEADING))
                            .text_color(theme.foreground.opacity(0.9))
                            .child(q.answer.clone()),
                    )
                })
        }))
}

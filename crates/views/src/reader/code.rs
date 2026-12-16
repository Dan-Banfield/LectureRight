//! Syntax-highlighted code block renderer powered by `syntect`, mapped cleanly to Sonora Dark/Light.

use std::ops::Range;
use std::sync::OnceLock;

use gpui::{
    App, ClipboardItem, Entity, FontWeight, HighlightStyle, IntoElement, ParentElement, Rgba,
    SharedString, Styled, StyledText, div, prelude::FluentBuilder as _, px, relative,
};
use state::{AppState, ToastKind};
use syntect::easy::HighlightLines;
use syntect::highlighting::{Style as SynStyle, ThemeSet};
use syntect::parsing::SyntaxSet;
use ui::{ActiveTheme as _, Badge, Button, Icon, SonoraTextExt as _, Text};

fn syntax_set() -> &'static SyntaxSet {
    static SS: OnceLock<SyntaxSet> = OnceLock::new();
    SS.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    static TS: OnceLock<ThemeSet> = OnceLock::new();
    TS.get_or_init(ThemeSet::load_defaults)
}

pub fn render_code_block(
    block_id: &str,
    language: &str,
    caption: Option<&str>,
    code: &str,
    app_state: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let is_dark = theme.mode.is_dark();

    let ss = syntax_set();
    let ts = theme_set();
    let syn_theme = if is_dark {
        &ts.themes["base16-eighties.dark"]
    } else {
        &ts.themes["InspiredGitHub"]
    };
    let syntax = ss
        .find_syntax_by_token(language)
        .or_else(|| ss.find_syntax_by_extension(language))
        .unwrap_or_else(|| ss.find_syntax_plain_text());

    let mut highlighter = HighlightLines::new(syntax, syn_theme);
    let mut full_text = String::with_capacity(code.len());
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();

    for line in code.split_inclusive('\n') {
        if let Ok(ranges) = highlighter.highlight_line(line, ss) {
            for (style, text) in ranges {
                let start = full_text.len();
                full_text.push_str(text);
                let end = full_text.len();
                if end > start {
                    highlights.push((start..end, syntect_to_gpui(style)));
                }
            }
        } else {
            full_text.push_str(line);
        }
    }

    let code_to_copy = code.to_string();
    let state_for_copy = app_state.clone();
    let copy_id = SharedString::from(format!("copy-code-{block_id}"));
    let lang_badge = if language.trim().is_empty() {
        "CODE".to_string()
    } else {
        language.to_uppercase()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(theme.radius)
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(7.0))
                .border_b_1()
                .border_color(theme.table_row_border)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(Badge::text(lang_badge))
                        .when_some(caption, |d, cap| {
                            d.child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_step(Text::Small, theme.font_size)
                                    .text_color(theme.muted_foreground)
                                    .child(cap.to_string()),
                            )
                        }),
                )
                .child(
                    Button::new(copy_id)
                        .ghost()
                        .small()
                        .icon(Icon::Copy)
                        .label("Copy")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(code_to_copy.clone()));
                            state_for_copy.update(cx, |st, cx| {
                                st.push_toast("Copied code block", None, ToastKind::Success, cx);
                            });
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(12.0))
                .font_family(theme.mono_font_family)
                .text_size(px((theme.font_size * 0.90).round()))
                .line_height(relative(1.5))
                .text_color(theme.foreground)
                .child(StyledText::new(full_text).with_highlights(highlights)),
        )
}

fn syntect_to_gpui(style: SynStyle) -> HighlightStyle {
    let fg = Rgba {
        r: style.foreground.r as f32 / 255.0,
        g: style.foreground.g as f32 / 255.0,
        b: style.foreground.b as f32 / 255.0,
        a: style.foreground.a as f32 / 255.0,
    };
    let mut out = HighlightStyle::color(fg.into());
    if style
        .font_style
        .contains(syntect::highlighting::FontStyle::BOLD)
    {
        out.font_weight = Some(FontWeight::BOLD);
    }
    if style
        .font_style
        .contains(syntect::highlighting::FontStyle::ITALIC)
    {
        out.font_style = Some(gpui::FontStyle::Italic);
    }
    out
}

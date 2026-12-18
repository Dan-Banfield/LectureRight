//! Pure-GPUI 2D mathematical box-model renderer for `MathBlock` (`MathNode` AST).
//! Supports stacked fractions with hairline rules, raised/lowered scripts, radical bars,
//! large Σ / ∫ / ∏ / lim operators with stacked limits, and bracketed matrices.

use gpui::{
    AnyElement, App, ClipboardItem, Entity, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::FluentBuilder as _, px,
};
use lectureright_core::note::{MathNode, parse_math};
use state::{AppState, ToastKind};
use ui::{ActiveTheme as _, Button, Icon, SonoraTextExt as _, Text, Theme};

pub fn render_math_block(
    block_id: &str,
    latex: &str,
    label: Option<&str>,
    explanation: Option<&str>,
    app_state: &Entity<AppState>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let parsed = parse_math(latex);
    let formula_el = render_node(&parsed, &theme, theme.font_size * 1.18);

    let raw_copy = latex.to_string();
    let state_copy = app_state.clone();
    let copy_id = SharedString::from(format!("copy-math-{block_id}"));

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
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .text_step(Text::Tiny, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(Icon::Sigma.glyph())
                        .child(label.unwrap_or("FORMULA").to_string()),
                )
                .child(
                    Button::new(copy_id)
                        .ghost()
                        .small()
                        .icon(Icon::Copy)
                        .label("LaTeX")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(raw_copy.clone()));
                            state_copy.update(cx, |st, cx| {
                                st.push_toast("Copied LaTeX formula", None, ToastKind::Success, cx);
                            });
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .py(px(8.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_center()
                .font_family(theme.math_font_family)
                .text_color(theme.foreground)
                .child(formula_el),
        )
        .when_some(explanation, |d, exp| {
            d.child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(theme.table_row_border)
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .child(exp.to_string()),
            )
        })
}

fn render_node(node: &MathNode, theme: &Theme, size: f32) -> AnyElement {
    let clamped = size.max(10.0);
    match node {
        MathNode::Row(items) => div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(2.0))
            .children(items.iter().map(|child| render_node(child, theme, clamped)))
            .into_any_element(),

        MathNode::Text(s) => div()
            .font_family(theme.font_family)
            .text_size(px(clamped))
            .child(s.clone())
            .into_any_element(),

        MathNode::Number(s) => div()
            .text_size(px(clamped))
            .tabular()
            .child(s.clone())
            .into_any_element(),

        MathNode::Identifier(s) => {
            let italic = s.len() == 1 && s.chars().all(|c| c.is_ascii_alphabetic());
            div()
                .text_size(px(clamped))
                .when(italic, |d| d.italic())
                .child(s.clone())
                .into_any_element()
        }

        MathNode::Operator(op) => {
            let spaced = matches!(
                op.as_str(),
                "=" | "+"
                    | "−"
                    | "≤"
                    | "≥"
                    | "≠"
                    | "≈"
                    | "∈"
                    | "∉"
                    | "⊂"
                    | "⊆"
                    | "∪"
                    | "∩"
                    | "→"
                    | "⇒"
                    | "↔"
                    | "⇔"
                    | "×"
                    | "·"
                    | "±"
                    | "↦"
                    | "⇝"
                    | "<"
                    | ">"
            );
            div()
                .text_size(px(clamped))
                .when(spaced, |d| d.px(px(4.0)))
                .text_color(theme.foreground.opacity(0.9))
                .child(op.clone())
                .into_any_element()
        }

        MathNode::Frac { num, den } => {
            let sub_size = (clamped * 0.84).max(11.0);
            div()
                .mx(px(4.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(5.0))
                        .pb(px(1.0))
                        .child(render_node(num, theme, sub_size)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(1.25))
                        .bg(theme.foreground.opacity(0.75)),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .pt(px(1.0))
                        .child(render_node(den, theme, sub_size)),
                )
                .into_any_element()
        }

        MathNode::SupSub { base, sup, sub } => {
            let script_size = (clamped * 0.72).max(10.0);
            div()
                .flex()
                .flex_row()
                .items_center()
                .child(render_node(base, theme, clamped))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .ml(px(1.0))
                        .when_some(sup.as_deref(), |col, s| {
                            col.child(
                                div()
                                    .mb(px(if sub.is_some() { 1.0 } else { clamped * 0.42 }))
                                    .child(render_node(s, theme, script_size)),
                            )
                        })
                        .when_some(sub.as_deref(), |col, s| {
                            col.child(
                                div()
                                    .mt(px(if sup.is_some() { 1.0 } else { clamped * 0.36 }))
                                    .child(render_node(s, theme, script_size)),
                            )
                        }),
                )
                .into_any_element()
        }

        MathNode::Sqrt { index, body } => {
            let idx_size = (clamped * 0.65).max(9.5);
            div()
                .mx(px(3.0))
                .flex()
                .flex_row()
                .items_center()
                .when_some(index.as_deref(), |d, idx| {
                    d.child(
                        div()
                            .mr(px(-2.0))
                            .mb(px(clamped * 0.45))
                            .child(render_node(idx, theme, idx_size)),
                    )
                })
                .child(div().text_size(px(clamped * 1.15)).mr(px(1.0)).child("√"))
                .child(
                    div()
                        .border_t_1()
                        .border_color(theme.foreground.opacity(0.8))
                        .px(px(4.0))
                        .pt(px(2.0))
                        .child(render_node(body, theme, clamped * 0.94)),
                )
                .into_any_element()
        }

        MathNode::BigOp {
            symbol,
            lower,
            upper,
        } => {
            let limit_size = (clamped * 0.68).max(10.0);
            let op_size = if symbol.len() <= 4 {
                clamped * 1.45
            } else {
                clamped * 1.05
            };
            div()
                .mx(px(4.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .when_some(upper.as_deref(), |col, u| {
                    col.child(div().mb(px(1.0)).child(render_node(u, theme, limit_size)))
                })
                .child(div().text_size(px(op_size)).child(symbol.clone()))
                .when_some(lower.as_deref(), |col, l| {
                    col.child(div().mt(px(1.0)).child(render_node(l, theme, limit_size)))
                })
                .into_any_element()
        }

        MathNode::Matrix { left, right, rows } => {
            let cell_size = (clamped * 0.90).max(11.0);
            let grid = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(6.0))
                .children(rows.iter().map(|row| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(14.0))
                        .children(row.iter().map(|cell| render_node(cell, theme, cell_size)))
                }));

            let wrapped = div()
                .mx(px(4.0))
                .px(px(4.0))
                .py(px(2.0))
                .when(!left.is_empty(), |d| {
                    d.border_l_2()
                        .border_t_1()
                        .border_b_1()
                        .rounded_l(px(if left == "(" { 6.0 } else { 2.0 }))
                        .border_color(theme.foreground.opacity(0.75))
                })
                .when(!right.is_empty(), |d| {
                    d.border_r_2()
                        .border_t_1()
                        .border_b_1()
                        .rounded_r(px(if right == ")" { 6.0 } else { 2.0 }))
                        .border_color(theme.foreground.opacity(0.75))
                })
                .child(grid);

            wrapped.into_any_element()
        }

        MathNode::Delim { left, right, body } => div()
            .flex()
            .flex_row()
            .items_center()
            .when(!left.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(clamped * 1.15))
                        .mr(px(1.0))
                        .child(left.clone()),
                )
            })
            .child(render_node(body, theme, clamped))
            .when(!right.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(clamped * 1.15))
                        .ml(px(1.0))
                        .child(right.clone()),
                )
            })
            .into_any_element(),
    }
}

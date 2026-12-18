use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Refineable as _, RenderOnce, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::icons::Icon;
use crate::metrics::{SonoraTextExt as _, Text};
use crate::theme::ActiveTheme as _;

/// Persistent text input model stored in a GPUI `Entity<TextInputState>`.
pub struct TextInputState {
    value: String,
    cursor: usize, // byte offset aligned to char boundaries
    placeholder: SharedString,
    multiline: bool,
    secret: bool,
    focus_handle: FocusHandle,
}

impl TextInputState {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            value: String::new(),
            cursor: 0,
            placeholder: placeholder.into(),
            multiline: false,
            secret: false,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn tab_stop(mut self) -> Self {
        self.focus_handle = self.focus_handle.tab_stop(true);
        self
    }

    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self.cursor = self.value.len();
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.cursor = self.value.len();
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.value.clear();
        self.cursor = 0;
        cx.notify();
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle.focus(window, cx);
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        if idx == 0 {
            return 0;
        }
        let mut i = idx.saturating_sub(1);
        while i > 0 && !self.value.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        if idx >= self.value.len() {
            return self.value.len();
        }
        let mut i = idx + 1;
        while i < self.value.len() && !self.value.is_char_boundary(i) {
            i += 1;
        }
        i
    }

    /// Returns `true` if Enter triggered submit (for single-line inputs).
    pub fn handle_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;

        if ctrl {
            match ks.key.as_str() {
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        let sanitized = if self.multiline {
                            text
                        } else {
                            text.replace(['\r', '\n'], " ")
                        };
                        self.insert_str(&sanitized);
                        cx.notify();
                    }
                    return false;
                }
                "c" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    return false;
                }
                "x" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    self.value.clear();
                    self.cursor = 0;
                    cx.notify();
                    return false;
                }
                "u" => {
                    self.value.drain(..self.cursor);
                    self.cursor = 0;
                    cx.notify();
                    return false;
                }
                "a" => {
                    self.cursor = self.value.len();
                    cx.notify();
                    return false;
                }
                _ => return false,
            }
        }

        match ks.key.as_str() {
            "backspace" => {
                if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.value.drain(prev..self.cursor);
                    self.cursor = prev;
                    cx.notify();
                }
                false
            }
            "delete" => {
                if self.cursor < self.value.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.value.drain(self.cursor..next);
                    cx.notify();
                }
                false
            }
            "left" => {
                self.cursor = self.prev_char_boundary(self.cursor);
                cx.notify();
                false
            }
            "right" => {
                self.cursor = self.next_char_boundary(self.cursor);
                cx.notify();
                false
            }
            "home" => {
                self.cursor = 0;
                cx.notify();
                false
            }
            "end" => {
                self.cursor = self.value.len();
                cx.notify();
                false
            }
            "enter" => {
                if self.multiline {
                    self.insert_str("\n");
                    cx.notify();
                    false
                } else {
                    true
                }
            }
            "space" => {
                self.insert_str(" ");
                cx.notify();
                false
            }
            _ => {
                if let Some(key_char) = &ks.key_char {
                    if !key_char.chars().any(|c| c.is_control()) {
                        self.insert_str(key_char);
                        cx.notify();
                    }
                } else if ks.key.len() == 1 {
                    let ch = if ks.modifiers.shift {
                        ks.key.to_uppercase()
                    } else {
                        ks.key.clone()
                    };
                    self.insert_str(&ch);
                    cx.notify();
                }
                false
            }
        }
    }

    fn insert_str(&mut self, text: &str) {
        self.cursor = self.cursor.min(self.value.len());
        self.value.insert_str(self.cursor, text);
        self.cursor += text.len();
    }
}

type SubmitHandler = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;
type ChangeHandler = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;

/// Sonora text field element (`metrics.field` height for single-line, auto/scroll for multi-line).
#[derive(IntoElement)]
pub struct Input {
    base: Stateful<gpui::Div>,
    state: Entity<TextInputState>,
    leading_icon: Option<Icon>,
    on_submit: Option<SubmitHandler>,
    on_change: Option<ChangeHandler>,
}

impl Input {
    pub fn new(id: impl Into<ElementId>, state: &Entity<TextInputState>) -> Self {
        Self {
            base: div().id(id.into()),
            state: state.clone(),
            leading_icon: None,
            on_submit: None,
            on_change: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    pub fn on_submit(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(handler));
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for Input {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Input {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();

        let (value, cursor, placeholder, multiline, secret, focus_handle) = {
            let st = self.state.read(cx);
            (
                st.value.clone(),
                st.cursor,
                st.placeholder.clone(),
                st.multiline,
                st.secret,
                st.focus_handle.clone(),
            )
        };
        let focused = focus_handle.is_focused(window);

        let display = if secret && !value.is_empty() {
            "•".repeat(value.chars().count())
        } else {
            value.clone()
        };

        let rendered_text = if display.is_empty() {
            div()
                .flex()
                .items_center()
                .text_color(theme.muted_foreground)
                .when(focused, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .w(px(1.5))
                            .h(px(theme.font_size * 1.15))
                            .mr(px(1.0))
                            .bg(theme.foreground),
                    )
                })
                .child(placeholder)
        } else if focused {
            let split = if secret {
                display.len()
            } else {
                cursor.min(display.len())
            };
            let (before, after) = display.split_at(split);
            div()
                .flex()
                .flex_row()
                .when(multiline, |d| d.flex_wrap())
                .items_center()
                .text_color(theme.foreground)
                .when(!before.is_empty(), |d| {
                    d.child(
                        div()
                            .when(!multiline, |d| {
                                d.min_w_0().overflow_hidden().flex().justify_end()
                            })
                            .child(before.to_string()),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .w(px(1.5))
                        .h(px(theme.font_size * 1.15))
                        .bg(theme.foreground),
                )
                .when(!after.is_empty(), |d| {
                    d.child(
                        div()
                            .when(!multiline, |d| d.min_w_0().overflow_hidden())
                            .child(after.to_string()),
                    )
                })
        } else {
            div().text_color(theme.foreground).child(display)
        };

        let state_for_down = self.state.clone();
        let state_for_key = self.state.clone();
        let on_submit = self.on_submit.clone();
        let on_change = self.on_change.clone();

        let mut el = self
            .base
            .track_focus(&focus_handle)
            .flex()
            .flex_row()
            .when(!multiline, |d| d.items_center().h(theme.metrics.field))
            .when(multiline, |d| d.items_start().min_h(px(110.0)).py(px(10.0)))
            .gap(px(8.0))
            .px(px(12.0))
            .rounded(theme.radius)
            .bg(theme.secondary)
            .border_1()
            .border_color(if focused {
                theme.foreground.opacity(0.65)
            } else {
                theme.border
            })
            .text_step(Text::Body, theme.font_size)
            .cursor_text()
            .role(gpui::accesskit::Role::TextInput)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let handle = state_for_down.read(cx).focus_handle().clone();
                handle.focus(window, cx);
            })
            .on_key_down(move |event, window, cx| {
                let mut submitted = false;
                let mut new_val = String::new();
                state_for_key.update(cx, |st, cx| {
                    submitted = st.handle_key_down(event, cx);
                    new_val = st.value().to_string();
                });
                if let Some(ref on_change) = on_change {
                    on_change(&new_val, window, cx);
                }
                if submitted && let Some(ref on_submit) = on_submit {
                    on_submit(&new_val, window, cx);
                }
            })
            .when_some(self.leading_icon, |d, icon| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .text_size(px(14.0))
                        .child(icon.glyph()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(!multiline, |d| d.whitespace_nowrap())
                    .child(rendered_text),
            );

        el.style().refine(&overrides);
        el
    }
}

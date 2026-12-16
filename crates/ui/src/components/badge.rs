use gpui::{
    App, FontWeight, Hsla, IntoElement, ParentElement, Refineable as _, RenderOnce, SharedString,
    Styled, Window, div, px,
};

use crate::metrics::{SonoraTextExt as _, Text};
use crate::theme::ActiveTheme as _;

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tint: Option<Hsla>,
    base: gpui::Div,
}

impl Badge {
    pub fn text(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tint: None,
            base: div(),
        }
    }

    pub fn tint(mut self, color: Hsla) -> Self {
        self.tint = Some(color);
        self
    }
}

impl Styled for Badge {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Badge {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme();
        let (bg, fg) = match self.tint {
            Some(c) => (c.opacity(0.16), c),
            None => (theme.muted, theme.muted_foreground),
        };
        let mut el = self
            .base
            .flex()
            .items_center()
            .justify_center()
            .h(px(18.0))
            .px(px(6.0))
            .rounded(px(999.0))
            .bg(bg)
            .text_color(fg)
            .font_weight(FontWeight::SEMIBOLD)
            .text_step(Text::Tiny, theme.font_size)
            .tabular()
            .child(self.label);
        el.style().refine(&overrides);
        el
    }
}

/// Tactile keycap hint with 2px bottom depth edge (Section 6).
#[derive(IntoElement)]
pub struct Kbd {
    keys: SharedString,
    large: bool,
    base: gpui::Div,
}

impl Kbd {
    pub fn new(keys: impl Into<SharedString>) -> Self {
        Self {
            keys: keys.into(),
            large: false,
            base: div(),
        }
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
}

impl Styled for Kbd {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Kbd {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme();
        let formatted = format_shortcut(&self.keys);
        let step = if self.large { Text::Small } else { Text::Tiny };
        let h = if self.large { px(22.0) } else { px(18.0) };

        let mut el = self
            .base
            .flex()
            .items_center()
            .justify_center()
            .h(h)
            .px(px(6.0))
            .rounded(px(f32::from(theme.radius).min(5.0)))
            .bg(theme.secondary)
            .border_1()
            .border_b_2()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .font_weight(FontWeight::MEDIUM)
            .text_step(step, theme.font_size)
            .child(formatted);
        el.style().refine(&overrides);
        el
    }
}

fn format_shortcut(raw: &str) -> String {
    raw.split('-')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "secondary" | "ctrl" => {
                if cfg!(target_os = "macos") {
                    "⌘".to_string()
                } else {
                    "Ctrl".to_string()
                }
            }
            "alt" => {
                if cfg!(target_os = "macos") {
                    "⌥".to_string()
                } else {
                    "Alt".to_string()
                }
            }
            "shift" => {
                if cfg!(target_os = "macos") {
                    "⇧".to_string()
                } else {
                    "Shift".to_string()
                }
            }
            other => other.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join(if cfg!(target_os = "macos") { "" } else { "+" })
}

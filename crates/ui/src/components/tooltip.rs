use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, Refineable as _, RenderOnce,
    SharedString, Stateful, Styled, Window, div,
};

/// Truncation-safe single-line text container (`.min_w_0().truncate()`).
#[derive(IntoElement)]
pub struct ClippedText {
    base: Stateful<gpui::Div>,
    text: SharedString,
}

impl ClippedText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            base: div().id(id.into()),
            text: text.into(),
        }
    }
}

impl Styled for ClippedText {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for ClippedText {
    fn render(mut self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let mut el = self
            .base
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(self.text);
        el.style().refine(&overrides);
        el
    }
}

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Refineable as _, RenderOnce, Stateful, Styled, Window, div, prelude::FluentBuilder as _,
};

use crate::theme::ActiveTheme as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Recessed Sonora sidebar panel with `1px` hairline edge divider (Section 6).
#[derive(IntoElement)]
pub struct Panel {
    base: Stateful<gpui::Div>,
    side: Side,
    width: Pixels,
    children: Vec<AnyElement>,
}

impl Panel {
    pub fn new(id: impl Into<ElementId>, side: Side, width: Pixels) -> Self {
        Self {
            base: div().id(id.into()),
            side,
            width,
            children: Vec::new(),
        }
    }
}

impl Styled for Panel {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Panel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Panel {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme();

        let mut el = self
            .base
            .h_full()
            .w(self.width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .when(self.side == Side::Left, |d| {
                d.border_r_1().border_color(theme.sidebar_border)
            })
            .when(self.side == Side::Right, |d| {
                d.border_l_1().border_color(theme.sidebar_border)
            })
            .children(self.children);

        el.style().refine(&overrides);
        el
    }
}

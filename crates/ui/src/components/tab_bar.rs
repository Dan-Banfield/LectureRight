use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Refineable as _,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::metrics::{SonoraTextExt as _, Text, tucked};
use crate::theme::ActiveTheme as _;

type PickHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Sonora segmented tab bar with `secondary` pill surface, `1px` border, and concentric `tucked()` tabs.
#[derive(IntoElement)]
pub struct TabBar {
    id: ElementId,
    base: Stateful<gpui::Div>,
    options: Vec<SharedString>,
    chosen: usize,
    on_pick: Option<PickHandler>,
}

impl TabBar {
    pub fn segmented(
        id: impl Into<ElementId>,
        options: Vec<SharedString>,
        chosen: usize,
        on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            options,
            chosen,
            on_pick: Some(Rc::new(on_pick)),
        }
    }
}

impl Styled for TabBar {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for TabBar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();
        let inner_radius = tucked(theme.radius, window);
        let tab_h = theme.metrics.control_small;

        let mut el = self
            .base
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(2.0))
            .p_1()
            .rounded(theme.radius)
            .bg(theme.secondary)
            .border_1()
            .border_color(theme.border)
            .role(gpui::accesskit::Role::TabList);

        for (idx, label) in self.options.into_iter().enumerate() {
            let active = idx == self.chosen;
            let on_pick = self.on_pick.clone();
            let tab_id = ElementId::Name(SharedString::from(format!("{:?}-tab-{}", self.id, idx)));
            el = el.child(
                div()
                    .id(tab_id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(tab_h)
                    .px(px(10.0))
                    .rounded(inner_radius)
                    .cursor_pointer()
                    .role(gpui::accesskit::Role::Tab)
                    .aria_label(label.clone())
                    .text_step(Text::Label, theme.font_size)
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .when(active, |d| d.bg(theme.sidebar_accent))
                    .when(!active, |d| {
                        d.hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                    })
                    .when_some(on_pick, |d, handler| {
                        d.on_click(move |_, window, cx| handler(idx, window, cx))
                    })
                    .child(label),
            );
        }

        el.style().refine(&overrides);
        el
    }
}

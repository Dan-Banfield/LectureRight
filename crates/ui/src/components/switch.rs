use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Refineable as _,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::motion::{Springs, Sprung};
use crate::theme::{ActiveTheme as _, lerp_hsla};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Sonora pill switch animating thumb & track colors cleanly (Section 6).
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    base: Stateful<gpui::Div>,
    checked: bool,
    disabled: bool,
    name: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl Switch {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            checked,
            disabled: false,
            name: None,
            on_click: None,
        }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Styled for Switch {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Switch {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();

        let target = if self.checked { 1.0 } else { 0.0 };
        let anim = window.use_keyed_state((self.id.clone(), "switch-pos"), cx, |_, _| {
            Sprung::new(target)
        });
        let t = anim
            .update(cx, |s, cx| {
                s.follow(target, Springs::responsive(), 0.005, window, cx)
            })
            .clamp(0.0, 1.0);

        let track_h = (f32::from(theme.metrics.control_small) * 0.85).round();
        let track_w = (track_h * 1.75).round();
        let pad = 2.0;
        let knob_size = (track_h - pad * 2.0).max(12.0);
        let travel = (track_w - knob_size - pad * 2.0).max(0.0);

        let track_bg = lerp_hsla(theme.muted, theme.primary, t);
        let knob_bg = lerp_hsla(theme.foreground, theme.primary_foreground, t);
        let aria = self
            .name
            .unwrap_or_else(|| SharedString::from("Toggle switch"));

        let mut el = self
            .base
            .flex()
            .items_center()
            .w(px(track_w))
            .h(px(track_h))
            .p(px(pad))
            .rounded(px(999.0))
            .bg(track_bg)
            .border_1()
            .border_color(theme.border)
            .role(gpui::accesskit::Role::Switch)
            .aria_label(aria)
            .when(self.disabled, |d| d.opacity(0.45))
            .when(!self.disabled, |d| {
                d.cursor_pointer().when_some(self.on_click, |d, handler| {
                    d.on_click(move |event, window, cx| handler(event, window, cx))
                })
            })
            .child(
                div()
                    .w(px(knob_size))
                    .h(px(knob_size))
                    .ml(px(travel * t))
                    .rounded(px(999.0))
                    .bg(knob_bg),
            );

        el.style().refine(&overrides);
        el
    }
}

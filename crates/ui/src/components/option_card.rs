use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Refineable as _, RenderOnce, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::metrics::{SonoraTextExt as _, Text};
use crate::motion::Glow;
use crate::theme::{ActiveTheme as _, crossfade};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Visual radio picker card for Settings (Section 6).
/// Selected state renders a 2px `foreground` ring offset outward by 2px (`radius + 4px`).
#[derive(IntoElement)]
pub struct OptionCard {
    id: ElementId,
    base: Stateful<gpui::Div>,
    thumb: Option<AnyElement>,
    label: SharedString,
    detail: Option<SharedString>,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl OptionCard {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            thumb: None,
            label: label.into(),
            detail: None,
            selected: false,
            on_click: None,
        }
    }

    pub fn thumb(mut self, thumb: impl IntoElement) -> Self {
        self.thumb = Some(thumb.into_any_element());
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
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

impl Styled for OptionCard {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for OptionCard {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();
        let glow = window.use_keyed_state((self.id.clone(), "opt-glow"), cx, |_, _| {
            Glow::default()
        });
        let hover_t = glow.update(cx, |g, cx| g.sample(window, cx));
        let bg = crossfade(theme.secondary, theme.secondary_hover, hover_t);
        let ring_radius = px(f32::from(theme.radius) + 4.0);
        let glow_hover = glow.clone();

        let inner = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(10.0))
            .rounded(theme.radius)
            .bg(bg)
            .border_1()
            .border_color(theme.border)
            .when_some(self.thumb, |d, thumb| d.child(thumb))
            .child(
                div()
                    .text_step(Text::Label, theme.font_size)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(self.label.clone()),
            )
            .when_some(self.detail, |d, detail| {
                d.child(
                    div()
                        .text_step(Text::Small, theme.font_size)
                        .text_color(theme.muted_foreground)
                        .child(detail),
                )
            });

        let mut el = self
            .base
            .p(px(2.0))
            .rounded(ring_radius)
            .border_2()
            .border_color(if self.selected {
                theme.foreground
            } else {
                gpui::Hsla::transparent_black()
            })
            .cursor_pointer()
            .role(gpui::accesskit::Role::RadioButton)
            .aria_label(self.label)
            .on_hover(move |hovered, window, cx| {
                glow_hover.update(cx, |g, _| g.set_hovered(*hovered));
                window.request_animation_frame();
            })
            .when_some(self.on_click, |d, handler| {
                d.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(inner);

        el.style().refine(&overrides);
        el
    }
}

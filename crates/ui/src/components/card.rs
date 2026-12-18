use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Refineable as _, RenderOnce, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::components::skeleton::Skeleton;
use crate::components::tooltip::ClippedText;
use crate::metrics::{SonoraTextExt as _, Text};
use crate::motion::{Glow, PRESS_SCALE_CARD, PressState};
use crate::theme::{ActiveTheme as _, crossfade};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Sonora unified list-item / tile card with `table_hover` glow and `PRESS_SCALE_CARD`.
#[derive(IntoElement)]
pub struct Card {
    id: ElementId,
    base: Stateful<gpui::Div>,
    eyebrow: Option<SharedString>,
    title: SharedString,
    meta: Option<SharedString>,
    trailing: Option<AnyElement>,
    chosen: bool,
    on_click: Option<ClickHandler>,
}

impl Card {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            eyebrow: None,
            title: title.into(),
            meta: None,
            trailing: None,
            chosen: false,
            on_click: None,
        }
    }

    pub fn eyebrow(mut self, text: impl Into<SharedString>) -> Self {
        self.eyebrow = Some(text.into());
        self
    }

    pub fn meta(mut self, text: impl Into<SharedString>) -> Self {
        self.meta = Some(text.into());
        self
    }

    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn skeleton(id: impl Into<ElementId>, cx: &App) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        div()
            .id(id.into())
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(14.0))
            .py(px(12.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.table_row_border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .w(px(320.0))
                    .child(Skeleton::new().w(px(90.0)).h(px(11.0)))
                    .child(Skeleton::new().w(px(280.0)).h(px(15.0)))
                    .child(Skeleton::new().w(px(160.0)).h(px(12.0))),
            )
            .child(Skeleton::new().w(px(110.0)).h(px(30.0)))
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Card {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();

        let glow =
            window.use_keyed_state((self.id.clone(), "card-glow"), cx, |_, _| Glow::default());
        let press = window.use_keyed_state((self.id.clone(), "card-press"), cx, |_, _| {
            PressState::new(PRESS_SCALE_CARD)
        });

        let hover_t = glow.update(cx, |g, cx| g.sample(window, cx));
        let scale = if self.on_click.is_some() {
            press.update(cx, |p, cx| p.scale(480.0, window, cx))
        } else {
            1.0
        };

        let base_bg = if self.chosen {
            theme.table_active
        } else {
            theme.secondary.opacity(0.45)
        };
        let bg = crossfade(base_bg, theme.table_hover, hover_t);
        let border = if self.chosen {
            theme.table_active_border
        } else {
            theme.border
        };

        let glow_hover = glow.clone();
        let press_hover = press.clone();
        let press_down = press.clone();
        let press_up = press.clone();
        let on_click = self.on_click.clone();
        let title_id = (self.id.clone(), "card-title");

        let mut el = self
            .base
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .px(px(14.0))
            .py(px(12.0))
            .rounded(theme.radius)
            .bg(bg)
            .border_1()
            .border_color(border)
            .role(gpui::accesskit::Role::ListItem)
            .aria_label(self.title.clone())
            .on_hover(move |hovered, window, cx| {
                glow_hover.update(cx, |g, _| g.set_hovered(*hovered));
                if !hovered {
                    press_hover.update(cx, |p, _| p.cancel());
                }
                window.refresh();
            })
            .when(on_click.is_some(), |d| {
                d.cursor_pointer()
                    .when((scale - 1.0).abs() > 0.0005, |d| d.layer_scale(scale))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        press_down.update(cx, |p, _| p.down());
                        window.refresh();
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        press_up.update(cx, |p, _| p.up());
                        window.refresh();
                    })
                    .when_some(on_click, |d, handler| {
                        d.on_click(move |event, window, cx| handler(event, window, cx))
                    })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .when_some(self.eyebrow, |col, eyebrow| {
                        col.child(
                            div()
                                .text_step(Text::Tiny, theme.font_size)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child(eyebrow),
                        )
                    })
                    .child(
                        ClippedText::new(title_id, self.title)
                            .text_step(Text::Body, theme.font_size)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground),
                    )
                    .when_some(self.meta, |col, meta| {
                        col.child(
                            div()
                                .text_step(Text::Small, theme.font_size)
                                .text_color(theme.muted_foreground)
                                .tabular()
                                .child(meta),
                        )
                    }),
            )
            .when_some(self.trailing, |d, trailing| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(trailing),
                )
            });

        el.style().refine(&overrides);
        el
    }
}

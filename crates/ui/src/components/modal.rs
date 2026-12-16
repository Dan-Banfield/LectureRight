use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Refineable as _, RenderOnce, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::components::button::Button;
use crate::icons::Icon;
use crate::metrics::{SonoraTextExt as _, Text};
use crate::motion::{RisingExt as _, VeilEntrance};
use crate::theme::ActiveTheme as _;

type DismissHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Sonora centered modal over `overlay` scrim with `Rising` entrance and `radius * 2` corners.
#[derive(IntoElement)]
pub struct Modal {
    id: ElementId,
    base: Stateful<gpui::Div>,
    title: SharedString,
    detail: Option<SharedString>,
    width: gpui::Pixels,
    body: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    on_dismiss: Option<DismissHandler>,
}

impl Modal {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            title: title.into(),
            detail: None,
            width: px(520.0),
            body: Vec::new(),
            actions: Vec::new(),
            on_dismiss: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn width(mut self, width: gpui::Pixels) -> Self {
        self.width = width;
        self
    }

    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    pub fn action(mut self, element: impl IntoElement) -> Self {
        self.actions.push(element.into_any_element());
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl Styled for Modal {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Modal {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();

        let entrance = window.use_keyed_state((self.id.clone(), "modal-rise"), cx, |_, _| {
            VeilEntrance::default()
        });
        let p = entrance.read(cx).progress(window, cx);

        let dismiss_backdrop = self.on_dismiss.clone();
        let dismiss_btn = self.on_dismiss.clone();
        let close_id = (self.id.clone(), "modal-close");

        let mut card = div()
            .id((self.id.clone(), "modal-card"))
            .w(self.width)
            .max_w((window.viewport_size().width - px(24.0)).clamp(px(0.0), px(760.0)))
            .max_h((window.viewport_size().height - px(24.0)).clamp(px(0.0), px(680.0)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(theme.metrics.inset)
            .rounded(theme.modal_radius())
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .role(gpui::accesskit::Role::Dialog)
            .aria_label(self.title.clone())
            .apply_veil(p)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_step(Text::Heading, theme.font_size)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.popover_foreground)
                                    .child(self.title),
                            )
                            .when_some(self.detail, |d, detail| {
                                d.child(
                                    div()
                                        .text_step(Text::Small, theme.font_size)
                                        .text_color(theme.muted_foreground)
                                        .child(detail),
                                )
                            }),
                    )
                    .when_some(dismiss_btn, |d, handler| {
                        d.child(
                            Button::new(close_id)
                                .ghost()
                                .small()
                                .icon(Icon::Close)
                                .aria_label_text("Close dialog")
                                .on_click(move |_: &ClickEvent, window, cx| handler(window, cx)),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(self.body),
            )
            .when(!self.actions.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .flex_wrap()
                        .pt(px(4.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .children(self.actions),
                )
            });

        card.style().refine(&overrides);

        self.base
            .absolute()
            .inset_0()
            // Keep scroll events inside the overlay even when the dialog reaches its limits.
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.overlay.opacity(0.55 * p))
            .when_some(dismiss_backdrop, |d, handler| {
                d.on_mouse_down(MouseButton::Left, move |_, window, cx| handler(window, cx))
            })
            .child(card)
    }
}

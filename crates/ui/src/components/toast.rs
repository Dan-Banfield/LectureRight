use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Refineable as _, RenderOnce, SharedString, Stateful, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::components::button::Button;
use crate::icons::Icon;
use crate::metrics::{SonoraTextExt as _, Text};
use crate::motion::{RisingExt as _, VeilEntrance};
use crate::theme::{ActiveTheme as _, lerp_hsla};

type DismissHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Sonner-style stackable Sonora notification toast (Section 6).
#[derive(IntoElement)]
pub struct Toast {
    id: ElementId,
    base: Stateful<gpui::Div>,
    strong: SharedString,
    detail: Option<SharedString>,
    tint: Option<Hsla>,
    progress: Option<f32>,
    on_dismiss: Option<DismissHandler>,
}

impl Toast {
    pub fn new(id: impl Into<ElementId>, strong: impl Into<SharedString>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            strong: strong.into(),
            detail: None,
            tint: None,
            progress: None,
            on_dismiss: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn tint(mut self, color: Hsla) -> Self {
        self.tint = Some(color);
        self
    }

    pub fn progress(mut self, value: f32) -> Self {
        self.progress = Some(value.clamp(0.0, 1.0));
        self
    }

    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl Styled for Toast {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Toast {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();
        let entrance = window.use_keyed_state((self.id.clone(), "toast-rise"), cx, |_, _| {
            VeilEntrance::default()
        });
        let p = entrance.read(cx).progress(window, cx);
        let detail_fg = lerp_hsla(theme.muted_foreground, theme.foreground, 0.2);
        let dismiss_id = (self.id.clone(), "toast-close");
        let detail = self.detail.filter(|text| !text.trim().is_empty());
        let has_detail = detail.is_some();

        let mut el = self
            .base
            .w(px(340.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(12.0))
            .rounded(theme.modal_radius())
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .apply_veil(p)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .when(has_detail, |row| row.items_start())
                    .gap(px(10.0))
                    .when_some(self.tint, |d, c| {
                        d.child(
                            div()
                                .when(has_detail, |dot| dot.mt(px(5.0)))
                                .w(px(8.0))
                                .h(px(8.0))
                                .flex_shrink_0()
                                .rounded(px(999.0))
                                .bg(c),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_step(Text::Label, theme.font_size)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(self.strong),
                            )
                            .when_some(detail, |col, detail| {
                                col.child(
                                    div()
                                        .text_step(Text::Small, theme.font_size)
                                        .text_color(detail_fg)
                                        .child(detail),
                                )
                            }),
                    )
                    .when_some(self.on_dismiss, |d, handler| {
                        d.child(
                            Button::new(dismiss_id)
                                .ghost()
                                .small()
                                .icon(Icon::Close)
                                .aria_label_text("Dismiss notification")
                                .on_click(move |ev, window, cx| handler(ev, window, cx)),
                        )
                    }),
            )
            .when_some(self.progress, |d, frac| {
                d.child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .rounded(px(999.0))
                        .bg(theme.muted)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(frac))
                                .rounded(px(999.0))
                                .bg(self.tint.unwrap_or(theme.progress_bar)),
                        ),
                )
            });

        el.style().refine(&overrides);
        el
    }
}

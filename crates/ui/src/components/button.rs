use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Refineable as _, RenderOnce, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};

use crate::icons::Icon;
use crate::metrics::{SonoraTextExt as _, Text};
use crate::motion::{Glow, PRESS_SCALE, PressState};
use crate::theme::{ActiveTheme as _, crossfade};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Ghost,
    Secondary,
    Outline,
    Primary,
    Destructive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    #[default]
    Regular,
    Large,
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Sonora tactile button with instant-on/100ms-out `Glow` hover and `Pressing` spring scale.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    base: Stateful<gpui::Div>,
    variant: ButtonVariant,
    size: ButtonSize,
    icon: Option<Icon>,
    label: Option<SharedString>,
    detail: Option<SharedString>,
    trailing: Option<SharedString>,
    aria_label: Option<SharedString>,
    selected: bool,
    disabled: bool,
    status: Option<Hsla>,
    on_click: Option<ClickHandler>,
}

impl Button {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            variant: ButtonVariant::Ghost,
            size: ButtonSize::Regular,
            icon: None,
            label: None,
            detail: None,
            trailing: None,
            aria_label: None,
            selected: false,
            disabled: false,
            status: None,
            on_click: None,
        }
    }

    pub fn ghost(mut self) -> Self {
        self.variant = ButtonVariant::Ghost;
        self
    }

    pub fn secondary(mut self) -> Self {
        self.variant = ButtonVariant::Secondary;
        self
    }

    pub fn outline(mut self) -> Self {
        self.variant = ButtonVariant::Outline;
        self
    }

    pub fn primary(mut self) -> Self {
        self.variant = ButtonVariant::Primary;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.variant = ButtonVariant::Destructive;
        self
    }

    pub fn small(mut self) -> Self {
        self.size = ButtonSize::Small;
        self
    }

    pub fn large(mut self) -> Self {
        self.size = ButtonSize::Large;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn trailing(mut self, trailing: impl Into<SharedString>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    pub fn aria_label_text(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn status(mut self, color: Hsla) -> Self {
        self.status = Some(color);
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

impl Styled for Button {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();

        let glow_state =
            window.use_keyed_state((self.id.clone(), "btn-glow"), cx, |_, _| Glow::default());
        let press_state = window.use_keyed_state((self.id.clone(), "btn-press"), cx, |_, _| {
            PressState::new(PRESS_SCALE)
        });

        let hover_t = glow_state.update(cx, |g, cx| g.sample(window, cx));
        let scale = if self.disabled {
            1.0
        } else {
            let approx_w = match (&self.label, self.size) {
                (Some(l), _) => (l.len() as f32 * 8.0 + 36.0).max(60.0),
                (None, ButtonSize::Small) => 28.0,
                (None, ButtonSize::Regular) => 34.0,
                (None, ButtonSize::Large) => 40.0,
            };
            press_state.update(cx, |p, cx| p.scale(approx_w, window, cx))
        };

        let (base_bg, hover_bg, fg, border_color) = match self.variant {
            ButtonVariant::Ghost => (
                if self.selected {
                    theme.sidebar_accent
                } else {
                    Hsla::transparent_black()
                },
                if self.selected {
                    theme.sidebar_accent
                } else {
                    theme.secondary_hover
                },
                theme.foreground,
                None,
            ),
            ButtonVariant::Secondary => (
                if self.selected {
                    theme.secondary_active
                } else {
                    theme.secondary
                },
                theme.secondary_hover,
                theme.foreground,
                Some(theme.border),
            ),
            ButtonVariant::Outline => (
                if self.selected {
                    theme.secondary_hover
                } else {
                    Hsla::transparent_black()
                },
                theme.secondary_hover,
                theme.foreground,
                Some(theme.border),
            ),
            ButtonVariant::Primary => (
                theme.primary,
                theme.primary_hover,
                theme.primary_foreground,
                None,
            ),
            ButtonVariant::Destructive => (
                theme.danger,
                theme.danger_hover,
                theme.danger_foreground,
                None,
            ),
        };

        let bg = if self.disabled {
            base_bg
        } else {
            crossfade(base_bg, hover_bg, hover_t)
        };

        let height = match self.size {
            ButtonSize::Small => theme.metrics.control_small,
            ButtonSize::Regular => theme.metrics.control,
            ButtonSize::Large => theme.metrics.field,
        };
        let icon_only = self.label.is_none() && self.detail.is_none() && self.trailing.is_none();
        let px_inset = match (icon_only, self.size) {
            (true, _) => px(0.0),
            (false, ButtonSize::Small) => px(9.0),
            (false, ButtonSize::Regular) => px(12.0),
            (false, ButtonSize::Large) => px(16.0),
        };
        let text_step = match self.size {
            ButtonSize::Small => Text::Label,
            ButtonSize::Regular | ButtonSize::Large => Text::Body,
        };

        let glow_for_hover = glow_state.clone();
        let press_for_hover = press_state.clone();
        let press_for_down = press_state.clone();
        let press_for_up = press_state.clone();
        let disabled = self.disabled;
        let on_click = self.on_click.clone();
        let aria = self
            .aria_label
            .clone()
            .or_else(|| self.label.clone())
            .unwrap_or_else(|| SharedString::from("Button"));

        let mut el = self
            .base
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(height)
            .min_w_0()
            .overflow_hidden()
            .when(icon_only, |d| d.flex_none().w(height))
            .when(!icon_only, |d| d.px(px_inset))
            .rounded(theme.radius)
            .bg(bg)
            .text_color(fg)
            .text_step(text_step, theme.font_size)
            .font_weight(FontWeight::MEDIUM)
            .role(gpui::accesskit::Role::Button)
            .aria_label(aria)
            .when_some(border_color, |d, bc| d.border_1().border_color(bc))
            .when(disabled, |d| d.opacity(0.45))
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .when((scale - 1.0).abs() > 0.0005, |d| d.layer_scale(scale))
                    .on_hover(move |hovered, window, cx| {
                        glow_for_hover.update(cx, |g, _| g.set_hovered(*hovered));
                        if !hovered {
                            press_for_hover.update(cx, |p, _| p.cancel());
                        }
                        window.refresh();
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        press_for_down.update(cx, |p, _| p.down());
                        window.refresh();
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        press_for_up.update(cx, |p, _| p.up());
                        window.refresh();
                    })
                    .when_some(on_click, |d, handler| {
                        d.on_click(move |event, window, cx| handler(event, window, cx))
                    })
            })
            .when_some(self.status, |d, color| {
                d.child(div().w(px(7.0)).h(px(7.0)).rounded(px(999.0)).bg(color))
            })
            .when_some(self.icon, |d, icon| {
                if matches!(
                    icon,
                    Icon::BookOpen | Icon::Copy | Icon::FileText | Icon::MoveFolder | Icon::Refresh
                ) {
                    return d.child(line_icon(icon, fg));
                }
                if icon == Icon::LogOut {
                    return d.child(logout_icon(fg));
                }
                if icon == Icon::Trash {
                    return d.child(trash_icon(fg));
                }
                if icon == Icon::Settings {
                    return d.child(settings_gear(fg));
                }
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(14.0))
                        .child(icon.glyph()),
                )
            })
            .when_some(self.label, |d, label| {
                d.child(div().min_w_0().truncate().child(label))
            })
            .when_some(self.detail, |d, detail| {
                d.child(
                    div()
                        .text_color(if self.variant == ButtonVariant::Primary {
                            theme.primary_foreground.opacity(0.75)
                        } else {
                            theme.muted_foreground
                        })
                        .text_step(Text::Small, theme.font_size)
                        .truncate()
                        .child(detail),
                )
            })
            .when_some(self.trailing, |d, trailing| {
                d.child(
                    div()
                        .ml_auto()
                        .text_color(theme.muted_foreground)
                        .text_step(Text::Small, theme.font_size)
                        .truncate()
                        .child(trailing),
                )
            });

        el.style().refine(&overrides);
        el
    }
}

// Draw the gear independently of platform symbol and emoji fonts.
fn settings_gear(color: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let mut path = gpui::PathBuilder::stroke(px(1.1));
            for ring in [false, true] {
                for i in 0..32 {
                    let angle = (i as f32 - 0.5) * std::f32::consts::TAU / 32.0;
                    let radius = if ring {
                        2.4
                    } else if i % 4 < 2 {
                        7.0
                    } else {
                        5.4
                    };
                    let pt =
                        center + gpui::point(px(radius * angle.cos()), px(radius * angle.sin()));
                    if i == 0 {
                        path.move_to(pt);
                    } else {
                        path.line_to(pt);
                    }
                }
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(16.0))
    .flex_none()
}

fn trash_icon(color: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut path = gpui::PathBuilder::stroke(px(1.4));
            let at = |x, y| bounds.origin + gpui::point(px(x), px(y));
            path.move_to(at(1., 4.));
            path.line_to(at(15., 4.));
            path.move_to(at(5.5, 4.));
            path.line_to(at(6., 1.5));
            path.line_to(at(10., 1.5));
            path.line_to(at(10.5, 4.));
            path.move_to(at(3., 4.));
            path.line_to(at(4., 14.5));
            path.line_to(at(12., 14.5));
            path.line_to(at(13., 4.));
            for x in [6.5, 9.5] {
                path.move_to(at(x, 6.5));
                path.line_to(at(x, 12.));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(16.0))
    .flex_none()
}

fn logout_icon(color: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut path = gpui::PathBuilder::stroke(px(1.5));
            let at = |x, y| bounds.origin + gpui::point(px(x), px(y));
            path.move_to(at(7., 1.5));
            path.line_to(at(1.5, 1.5));
            path.line_to(at(1.5, 14.5));
            path.line_to(at(7., 14.5));
            path.move_to(at(6., 8.));
            path.line_to(at(14., 8.));
            path.move_to(at(10., 4.));
            path.line_to(at(14., 8.));
            path.line_to(at(10., 12.));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(16.0))
    .flex_none()
}

fn line_icon(icon: Icon, color: Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut path = gpui::PathBuilder::stroke(px(1.25));
            let at = |x, y| bounds.origin + gpui::point(px(x), px(y));
            match icon {
                Icon::BookOpen => {
                    for edge in [1., 15.] {
                        path.move_to(at(8., 4.));
                        path.curve_to(at(edge, 2.5), at((8. + edge) / 2., 1.5));
                        path.line_to(at(edge, 13.));
                        path.curve_to(at(8., 14.5), at((8. + edge) / 2., 12.));
                    }
                    path.line_to(at(8., 4.));
                }
                Icon::Copy => {
                    path.move_to(at(4., 10.));
                    path.line_to(at(2., 10.));
                    path.line_to(at(2., 1.5));
                    path.line_to(at(10., 1.5));
                    path.line_to(at(10., 4.));
                    path.move_to(at(6., 6.));
                    path.line_to(at(14., 6.));
                    path.line_to(at(14., 14.5));
                    path.line_to(at(6., 14.5));
                    path.close();
                }
                Icon::FileText => {
                    for y in [3.5, 8., 12.5] {
                        path.move_to(at(2., y));
                        path.line_to(at(14., y));
                    }
                }
                Icon::MoveFolder => {
                    path.move_to(at(1.5, 3.));
                    path.line_to(at(1.5, 9.));
                    path.line_to(at(14., 9.));
                    path.move_to(at(9.5, 4.5));
                    path.line_to(at(14., 9.));
                    path.line_to(at(9.5, 13.5));
                }
                Icon::Refresh => {
                    path.move_to(at(14., 9.));
                    path.curve_to(at(8., 14.), at(13., 14.));
                    path.curve_to(at(2., 8.), at(2., 14.));
                    path.curve_to(at(8., 2.), at(2., 2.));
                    path.curve_to(at(14., 6.), at(12., 2.));
                    path.move_to(at(14., 1.5));
                    path.line_to(at(14., 6.));
                    path.line_to(at(9.5, 6.));
                }
                _ => unreachable!(),
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(16.0))
    .flex_none()
}

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Refineable as _, RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};

use crate::icons::Icon;
use crate::metrics::{SonoraTextExt as _, Text, tucked};
use crate::motion::{RisingExt as _, VeilEntrance};
use crate::theme::{ActiveTheme as _, Glass as _};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub struct MenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub destructive: bool,
    pub on_click: ClickHandler,
}

impl MenuItem {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            destructive: false,
            on_click: Rc::new(on_click),
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

/// Frosted Sonora flat action menu (`popover_surface` + `Rising` entrance + `tucked()` items).
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    base: Stateful<gpui::Div>,
    items: Vec<MenuItem>,
}

impl Menu {
    pub fn new(id: impl Into<ElementId>, items: Vec<MenuItem>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            items,
        }
    }
}

impl Styled for Menu {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Menu {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme().clone();
        let inner_radius = tucked(theme.radius, window);
        let entrance = window.use_keyed_state((self.id.clone(), "menu-rise"), cx, |_, _| {
            VeilEntrance::default()
        });
        let p = entrance.read(cx).progress(window, cx);

        let mut el = self
            .base
            .min_w(px(180.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p_1()
            .rounded(theme.radius)
            .popover_surface(cx)
            .border_1()
            .border_color(theme.border)
            .apply_veil(p)
            .role(gpui::accesskit::Role::Menu);

        for item in self.items {
            let fg = if item.destructive {
                theme.status_error
            } else {
                theme.popover_foreground
            };
            let on_click = item.on_click.clone();
            el = el.child(
                div()
                    .id(SharedString::from(format!("menu-{}", item.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .h(theme.metrics.control_small)
                    .px(px(10.0))
                    .rounded(inner_radius)
                    .text_step(Text::Label, theme.font_size)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover))
                    .on_click(move |ev, window, cx| on_click(ev, window, cx))
                    .when_some(item.icon, |d, icon| {
                        d.child(div().text_size(px(13.0)).child(icon.glyph()))
                    })
                    .child(item.label),
            );
        }

        el.style().refine(&overrides);
        el
    }
}

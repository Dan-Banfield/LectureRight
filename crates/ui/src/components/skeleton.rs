use std::sync::OnceLock;
use std::time::Instant;

use gpui::{App, IntoElement, Refineable as _, RenderOnce, Styled, Window, div};

use crate::theme::ActiveTheme as _;

fn shared_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Synced skeleton shimmer placeholder (pulses opacity 0.4..0.7 over 1400ms on a shared clock).
#[derive(IntoElement)]
pub struct Skeleton {
    base: gpui::Div,
}

impl Default for Skeleton {
    fn default() -> Self {
        Self::new()
    }
}

impl Skeleton {
    pub fn new() -> Self {
        Self { base: div() }
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Skeleton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let theme = cx.theme();
        let alpha = if cx.reduce_motion() {
            0.55
        } else {
            let phase = (shared_epoch().elapsed().as_secs_f32() / 1.4) * std::f32::consts::TAU;
            window.request_animation_frame();
            0.55 + 0.15 * phase.sin()
        };

        let mut el = self
            .base
            .rounded(theme.radius)
            .bg(theme.muted.opacity(alpha));
        el.style().refine(&overrides);
        el
    }
}

use std::time::{Duration, Instant};

use gpui::{App, Global, Hsla, Pixels, Rgba, Styled, px, rgba};

use crate::metrics::{Metrics, Rounding};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Complete Sonora design token set stored as a GPUI Global.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub font_family: &'static str,
    pub mono_font_family: &'static str,
    pub math_font_family: &'static str,
    pub font_size: f32,
    pub rounding: Rounding,
    pub radius: Pixels,
    pub blur: bool,
    pub metrics: Metrics,

    // Base surface & text tokens (Section 3.2)
    pub background: Hsla,
    pub foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub border: Hsla,
    pub secondary: Hsla,
    pub secondary_hover: Hsla,
    pub secondary_active: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub primary_hover: Hsla,
    pub danger: Hsla,
    pub danger_foreground: Hsla,
    pub danger_hover: Hsla,
    pub popover: Hsla,
    pub popover_foreground: Hsla,
    pub overlay: Hsla,
    pub overlay_foreground: Hsla,
    pub selection: Hsla,
    pub progress_bar: Hsla,
    pub sidebar: Hsla,
    pub sidebar_accent: Hsla,
    pub sidebar_border: Hsla,
    pub title_bar_border: Hsla,
    pub table_head: Hsla,
    pub table_head_foreground: Hsla,
    pub table_row_border: Hsla,
    pub table_hover: Hsla,
    pub table_active: Hsla,
    pub table_active_border: Hsla,
    pub status_error: Hsla,
    pub status_success: Hsla,
    pub status_warning: Hsla,
    pub status_info: Hsla,
}

impl Global for Theme {}
#[derive(Default)]
struct FadeEpoch(u64);
impl Global for FadeEpoch {}

fn hex(value: u32) -> Hsla {
    rgba(value).into()
}

impl Theme {
    pub fn dark() -> Self {
        let font_size = Metrics::DESIGN;
        let rounding = Rounding::Subtle;
        Self {
            mode: ThemeMode::Dark,
            font_family: "Inter",
            mono_font_family: "JetBrainsMono Nerd Font",
            math_font_family: "Noto Sans Math",
            font_size,
            rounding,
            radius: rounding.radius(),
            blur: true,
            metrics: Metrics::new(font_size),

            background: hex(0x0b0b0bff),
            foreground: hex(0xfafafaff),
            muted: hex(0x262626ff),
            muted_foreground: hex(0x919191ff),
            border: hex(0x50505066),
            secondary: hex(0x171717ff),
            secondary_hover: hex(0x36363666),
            secondary_active: hex(0x4d4d4d66),
            primary: hex(0xfafafaff),
            primary_foreground: hex(0x171717ff),
            primary_hover: hex(0xe5e5e5b3),
            danger: hex(0x7f1d1dff),
            danger_foreground: hex(0xfef2f2ff),
            danger_hover: hex(0x8b2020b3),
            popover: hex(0x141414ff),
            popover_foreground: hex(0xfafafaff),
            overlay: hex(0x0000008c),
            overlay_foreground: hex(0xfafafaff),
            selection: hex(0x1d4ed8ff),
            progress_bar: hex(0xf5f5f5ff),
            sidebar: hex(0x070707ff),
            sidebar_accent: hex(0x50505066),
            sidebar_border: hex(0x181818ff),
            title_bar_border: hex(0x262626ff),
            table_head: hex(0x171717cc),
            table_head_foreground: hex(0x8a8a8aff),
            table_row_border: hex(0x262626b3),
            table_hover: hex(0x50505033),
            table_active: hex(0x1e40af33),
            table_active_border: hex(0x1d4ed8ff),
            status_error: hex(0xff6369ff),
            status_success: hex(0x4ade80ff),
            status_warning: hex(0xfbbf24ff),
            status_info: hex(0x60a5faff),
        }
    }

    pub fn light() -> Self {
        let font_size = Metrics::DESIGN;
        let rounding = Rounding::Subtle;
        Self {
            mode: ThemeMode::Light,
            font_family: "Inter",
            mono_font_family: "JetBrainsMono Nerd Font",
            math_font_family: "Noto Sans Math",
            font_size,
            rounding,
            radius: rounding.radius(),
            blur: true,
            metrics: Metrics::new(font_size),

            background: hex(0xfafafaff),
            foreground: hex(0x171717ff),
            muted: hex(0xe5e5e5ff),
            muted_foreground: hex(0x5e5e5eff),
            border: hex(0x9b9b9b66),
            secondary: hex(0xf5f5f5ff),
            secondary_hover: hex(0xd5d5d566),
            secondary_active: hex(0xb7b7b766),
            primary: hex(0x171717ff),
            primary_foreground: hex(0xfafafaff),
            primary_hover: hex(0x262626b3),
            danger: hex(0xb91c1cff),
            danger_foreground: hex(0xfef2f2ff),
            danger_hover: hex(0x991b1bc1),
            popover: hex(0xffffffff),
            popover_foreground: hex(0x171717ff),
            overlay: hex(0x0000008c),
            overlay_foreground: hex(0xfafafaff),
            selection: hex(0x2563ebff),
            progress_bar: hex(0x262626ff),
            sidebar: hex(0xedededff),
            sidebar_accent: hex(0xcdcdcd66),
            sidebar_border: hex(0xe4e4e4ff),
            title_bar_border: hex(0xd4d4d4ff),
            table_head: hex(0xf5f5f5e6),
            table_head_foreground: hex(0x666666ff),
            table_row_border: hex(0xd4d4d4b3),
            table_hover: hex(0xcdcdcd33),
            table_active: hex(0x2563eb1f),
            table_active_border: hex(0x2563ebff),
            status_error: hex(0xdc2626ff),
            status_success: hex(0x16a34aff),
            status_warning: hex(0xd97706ff),
            status_info: hex(0x2563ebff),
        }
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn with_font_size(mut self, font_size: f32) -> Self {
        let clamped = font_size.clamp(11.0, 20.0);
        self.font_size = clamped;
        self.metrics = Metrics::new(clamped);
        self
    }

    pub fn with_rounding(mut self, rounding: Rounding) -> Self {
        self.rounding = rounding;
        self.radius = rounding.radius();
        self
    }

    pub fn with_blur(mut self, blur: bool) -> Self {
        self.blur = blur;
        self
    }

    /// Large surface corner radius (`radius * 2.0`, capped at `20px`).
    pub fn modal_radius(&self) -> Pixels {
        px((f32::from(self.radius) * 2.0).min(20.0))
    }

    /// Linearly interpolate all color tokens in RGBA space for smooth theme crossfade.
    pub fn lerp(&self, target: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            mode: target.mode,
            font_family: target.font_family,
            mono_font_family: target.mono_font_family,
            math_font_family: target.math_font_family,
            font_size: target.font_size,
            rounding: target.rounding,
            radius: target.radius,
            blur: target.blur,
            metrics: target.metrics,
            background: lerp_hsla(self.background, target.background, t),
            foreground: lerp_hsla(self.foreground, target.foreground, t),
            muted: lerp_hsla(self.muted, target.muted, t),
            muted_foreground: lerp_hsla(self.muted_foreground, target.muted_foreground, t),
            border: lerp_hsla(self.border, target.border, t),
            secondary: lerp_hsla(self.secondary, target.secondary, t),
            secondary_hover: lerp_hsla(self.secondary_hover, target.secondary_hover, t),
            secondary_active: lerp_hsla(self.secondary_active, target.secondary_active, t),
            primary: lerp_hsla(self.primary, target.primary, t),
            primary_foreground: lerp_hsla(self.primary_foreground, target.primary_foreground, t),
            primary_hover: lerp_hsla(self.primary_hover, target.primary_hover, t),
            danger: lerp_hsla(self.danger, target.danger, t),
            danger_foreground: lerp_hsla(self.danger_foreground, target.danger_foreground, t),
            danger_hover: lerp_hsla(self.danger_hover, target.danger_hover, t),
            popover: lerp_hsla(self.popover, target.popover, t),
            popover_foreground: lerp_hsla(self.popover_foreground, target.popover_foreground, t),
            overlay: lerp_hsla(self.overlay, target.overlay, t),
            overlay_foreground: lerp_hsla(self.overlay_foreground, target.overlay_foreground, t),
            selection: lerp_hsla(self.selection, target.selection, t),
            progress_bar: lerp_hsla(self.progress_bar, target.progress_bar, t),
            sidebar: lerp_hsla(self.sidebar, target.sidebar, t),
            sidebar_accent: lerp_hsla(self.sidebar_accent, target.sidebar_accent, t),
            sidebar_border: lerp_hsla(self.sidebar_border, target.sidebar_border, t),
            title_bar_border: lerp_hsla(self.title_bar_border, target.title_bar_border, t),
            table_head: lerp_hsla(self.table_head, target.table_head, t),
            table_head_foreground: lerp_hsla(
                self.table_head_foreground,
                target.table_head_foreground,
                t,
            ),
            table_row_border: lerp_hsla(self.table_row_border, target.table_row_border, t),
            table_hover: lerp_hsla(self.table_hover, target.table_hover, t),
            table_active: lerp_hsla(self.table_active, target.table_active, t),
            table_active_border: lerp_hsla(self.table_active_border, target.table_active_border, t),
            status_error: lerp_hsla(self.status_error, target.status_error, t),
            status_success: lerp_hsla(self.status_success, target.status_success, t),
            status_warning: lerp_hsla(self.status_warning, target.status_warning, t),
            status_info: lerp_hsla(self.status_info, target.status_info, t),
        }
    }

    /// Animate the global Theme from its current state to `target` over 320ms (ease-out cubic).
    pub fn fade(target: Theme, cx: &mut App) {
        Self::apply(target, true, cx)
    }
    pub fn apply(target: Theme, animate: bool, cx: &mut App) {
        let epoch = cx.try_global::<FadeEpoch>().map_or(1, |e| e.0 + 1);
        cx.set_global(FadeEpoch(epoch));
        if !animate || cx.reduce_motion() {
            cx.set_global(target);
            cx.refresh_windows();
            return;
        }
        let from = cx.theme().clone();
        let start = Instant::now();
        let duration = Duration::from_millis(320);

        cx.spawn(async move |cx| {
            loop {
                let elapsed = start.elapsed();
                let raw = (elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - raw).powi(3);
                let step = if raw >= 1.0 {
                    target.clone()
                } else {
                    from.lerp(&target, eased)
                };

                let current = cx.update(|cx| {
                    if cx.global::<FadeEpoch>().0 != epoch {
                        return false;
                    }
                    cx.set_global(step);
                    cx.refresh_windows();
                    true
                });

                if !current || raw >= 1.0 {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_micros(16_667))
                    .await;
            }
        })
        .detach();
    }
}

/// Alpha-weighted RGBA crossfade so translucent hover colors never muddy mid-transition.
pub fn crossfade(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let a: Rgba = from.into();
    let b: Rgba = to.into();
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= 0.0001 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }
        .into();
    }
    let w_a = a.a * (1.0 - t);
    let w_b = b.a * t;
    let inv = 1.0 / (w_a + w_b).max(0.0001);
    Rgba {
        r: (a.r * w_a + b.r * w_b) * inv,
        g: (a.g * w_a + b.g * w_b) * inv,
        b: (a.b * w_a + b.b * w_b) * inv,
        a: alpha,
    }
    .into()
}

pub fn lerp_hsla(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let a: Rgba = from.into();
    let b: Rgba = to.into();
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

/// Three Sonora frosted glass tiers gated by `theme.blur`.
pub trait Glass: Styled + Sized {
    fn glass(self, cx: &App) -> Self {
        let theme = cx.theme();
        if theme.blur {
            self.bg(theme.popover.opacity(0.20)).backdrop_blur(px(8.0))
        } else {
            self.bg(theme.popover.opacity(0.92))
        }
    }

    fn popover_surface(self, cx: &App) -> Self {
        let theme = cx.theme();
        if theme.blur {
            self.bg(theme.popover.opacity(0.82)).backdrop_blur(px(8.0))
        } else {
            self.bg(theme.popover)
        }
    }

    fn bar_surface(self, cx: &App) -> Self {
        let theme = cx.theme();
        if theme.blur {
            self.backdrop_blur(px(18.0))
                .backdrop_saturate(1.8)
                .backdrop_tint(theme.popover, 0.70)
        } else {
            self.bg(theme.background)
        }
    }
}

impl<E: Styled + Sized> Glass for E {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_lerp_endpoints() {
        let dark = Theme::dark();
        let light = Theme::light();
        let start = dark.lerp(&light, 0.0);
        let end = dark.lerp(&light, 1.0);
        let dark_bg: Rgba = dark.background.into();
        let start_bg: Rgba = start.background.into();
        let light_bg: Rgba = light.background.into();
        let end_bg: Rgba = end.background.into();
        assert!((dark_bg.r - start_bg.r).abs() < 1e-4);
        assert!((light_bg.r - end_bg.r).abs() < 1e-4);
    }

    #[test]
    fn crossfade_preserves_opaque_target_rgb() {
        let transparent = Hsla::transparent_black();
        let target: Hsla = rgba(0x50505066).into();
        let mid = crossfade(transparent, target, 0.5);
        let mid_rgba: Rgba = mid.into();
        let tgt_rgba: Rgba = target.into();
        assert!((mid_rgba.r - tgt_rgba.r).abs() < 1e-3);
        assert!((mid_rgba.a - tgt_rgba.a * 0.5).abs() < 1e-3);
    }
}

use std::sync::Arc;

use gpui::{FontFeatures, Pixels, Styled, Window, px, relative};

pub const LEADING: f32 = 1.25;
pub const READING_LEADING: f32 = 1.62;
pub const STACKED_LEADING: f32 = 1.12;

/// Sonora typography scale steps (Section 4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Tiny,
    Small,
    Label,
    Body,
    Heading,
    Large,
    Title,
    Display,
}

impl Text {
    pub fn ratio(self) -> f32 {
        match self {
            Self::Tiny => 0.77,
            Self::Small => 0.85,
            Self::Label => 0.92,
            Self::Body => 1.00,
            Self::Heading => 1.15,
            Self::Large => 1.38,
            Self::Title => 1.69,
            Self::Display => 2.15,
        }
    }

    pub fn size(self, base_font_size: f32) -> Pixels {
        px((base_font_size * self.ratio()).round().max(11.0))
    }
}

/// Apply OpenType tabular numerals (`tnum`) so counters, dates, and metrics never jitter.
pub fn tabular_features() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

pub trait SonoraTextExt: Styled + Sized {
    fn text_step(self, step: Text, base_font_size: f32) -> Self {
        self.text_size(step.size(base_font_size))
            .line_height(relative(LEADING))
    }

    fn tabular(self) -> Self {
        self.font_features(tabular_features())
    }
}

impl<E: Styled + Sized> SonoraTextExt for E {}

/// Corner radius presets (Section 4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    Square,
    Subtle,
    Rounded,
    Round,
}

impl Rounding {
    pub fn radius(self) -> Pixels {
        match self {
            Self::Square => px(0.0),
            Self::Subtle => px(6.0),
            Self::Rounded => px(10.0),
            Self::Round => px(20.0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Subtle => "Subtle",
            Self::Rounded => "Rounded",
            Self::Round => "Round",
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::Square, Self::Subtle, Self::Rounded, Self::Round]
    }
}

/// Concentric inner corner radius for elements nested with `p_1` inside a `1px`-bordered parent.
pub fn tucked(outer_radius: Pixels, window: &Window) -> Pixels {
    let rem = f32::from(window.rem_size());
    let inset = window.pixel_snap(px(rem * 0.25)) + window.pixel_snap(px(1.0));
    tucked_raw(outer_radius, inset)
}

pub fn tucked_raw(outer_radius: Pixels, inset: Pixels) -> Pixels {
    px((f32::from(outer_radius) - f32::from(inset)).max(0.0))
}

/// Proportional density metrics driven by a single base font size (Section 4.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub text: f32,
    pub pad: Pixels,
    pub inset: Pixels,
    pub control_small: Pixels,
    pub control: Pixels,
    pub field: Pixels,
    pub title_bar: Pixels,
    pub row: Pixels,
    pub list_row: Pixels,
    pub page: Pixels,
}

impl Metrics {
    pub const DESIGN: f32 = 14.0;

    pub fn new(base: f32) -> Self {
        Self {
            text: base,
            pad: px(8.0),
            inset: px(24.0),
            control_small: Self::roomy(26.0, base * 1.7),
            control: Self::roomy(32.0, base * 2.0),
            field: Self::roomy(36.0, base * 2.6),
            title_bar: Self::roomy(36.0, base * 2.4),
            row: Self::roomy(42.0, base * 2.8),
            list_row: Self::roomy(52.0, base * 3.5),
            page: px(1280.0),
        }
    }

    fn roomy(min_px: f32, scaled: f32) -> Pixels {
        px(min_px.max(scaled).round())
    }
}

/// Responsive layout ladder classified from available content width (Section 4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    Tight,
    Snug,
    Roomy,
    Wide,
    Vast,
    Grand,
}

impl Room {
    pub fn of(width: Pixels) -> Self {
        let w = f32::from(width);
        if w >= 1440.0 {
            Self::Grand
        } else if w >= 1180.0 {
            Self::Vast
        } else if w >= 740.0 {
            Self::Wide
        } else if w >= 620.0 {
            Self::Roomy
        } else if w >= 420.0 {
            Self::Snug
        } else {
            Self::Tight
        }
    }

    pub fn at_least(self, min: Self) -> bool {
        self >= min
    }
}

/// Guards layout measurements against `< 0.5px` floating-point jitter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Steady {
    last: Option<f32>,
}

impl Steady {
    pub fn update(&mut self, value: Pixels) -> Pixels {
        let v = f32::from(value);
        match self.last {
            Some(prev) if (v - prev).abs() < 0.5 => px(prev),
            _ => {
                self.last = Some(v);
                px(v)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_scale_matches_spec_at_14px() {
        assert_eq!(Text::Tiny.size(12.0), px(11.0));
        assert_eq!(Text::Tiny.size(14.0), px(11.0));
        assert_eq!(Text::Small.size(14.0), px(12.0));
        assert_eq!(Text::Label.size(14.0), px(13.0));
        assert_eq!(Text::Body.size(14.0), px(14.0));
        assert_eq!(Text::Heading.size(14.0), px(16.0));
        assert_eq!(Text::Large.size(14.0), px(19.0));
        assert_eq!(Text::Title.size(14.0), px(24.0));
        assert_eq!(Text::Display.size(14.0), px(30.0));
    }

    #[test]
    fn tucked_clamps_to_zero() {
        assert_eq!(tucked_raw(px(10.0), px(5.0)), px(5.0));
        assert_eq!(tucked_raw(px(3.0), px(5.0)), px(0.0));
    }

    #[test]
    fn room_breakpoints() {
        assert_eq!(Room::of(px(300.0)), Room::Tight);
        assert_eq!(Room::of(px(420.0)), Room::Snug);
        assert_eq!(Room::of(px(620.0)), Room::Roomy);
        assert_eq!(Room::of(px(740.0)), Room::Wide);
        assert_eq!(Room::of(px(1180.0)), Room::Vast);
        assert_eq!(Room::of(px(1440.0)), Room::Grand);
    }
}

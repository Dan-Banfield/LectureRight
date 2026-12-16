//! Domain-agnostic Sonora GPUI Design System (`crates/ui`).
//! Depends solely on `gpui` with zero application-domain knowledge.

pub mod components;
pub mod icons;
pub mod metrics;
pub mod motion;
pub mod scroller;
pub mod theme;

pub use components::*;
pub use icons::Icon;
pub use metrics::{
    LEADING, Metrics, READING_LEADING, Room, Rounding, STACKED_LEADING, SonoraTextExt, Steady,
    Text, tabular_features, tucked, tucked_raw,
};
pub use motion::{
    DIM_DURATION, Glow, Motion, PRESS_LANDED, PRESS_REACH, PRESS_SCALE, PRESS_SCALE_CARD,
    PressState, RisingExt, Springs, Sprung, VeilEntrance, ease_in_out, ease_out_cubic,
    ease_out_expo, ease_out_quad, ease_out_quint, spring,
};
pub use scroller::{MIN_DIMENSION, RUBBER_C, Scrollbar, Scroller, rubber_band, unrubber_band};
pub use theme::{ActiveTheme, Glass, Theme, ThemeMode, crossfade, lerp_hsla};

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{App, SpringConfig, SpringState, Styled, Window, px};

/// Maximum per-frame timestep clamp so window stalls never cause animation jumps.
pub const STEP_STALL: f32 = 0.064;

/// Instant-on hover fade-out duration (`100ms`).
pub const DIM_DURATION: Duration = Duration::from_millis(100);

/// Reach-normalized tactile press parameters (Section 5.4).
pub const PRESS_SCALE: f32 = 0.96;
pub const PRESS_SCALE_CARD: f32 = 0.975;
pub const PRESS_REACH: f32 = 120.0;
pub const PRESS_LANDED: f32 = 0.85;

/// Author a damped harmonic spring intuitively via `(duration_secs, bounce)`.
pub fn spring(duration_secs: f32, bounce: f32) -> SpringConfig {
    let omega = TAU / duration_secs.max(0.001);
    let stiffness = omega * omega;
    let damping = 2.0 * (1.0 - bounce).max(0.0) * omega;
    SpringConfig::new(stiffness, damping, 1.0)
}

/// Sonora spring presets (Section 5.2).
pub struct Springs;

impl Springs {
    pub fn press() -> SpringConfig {
        spring(0.10, 0.0)
    }

    pub fn release() -> SpringConfig {
        spring(0.25, 0.15)
    }

    pub fn resize() -> SpringConfig {
        spring(0.18, 0.0)
    }

    pub fn unfold() -> SpringConfig {
        spring(0.33, 0.20)
    }

    pub fn overscroll() -> SpringConfig {
        spring(0.38, 0.0)
    }

    pub fn responsive() -> SpringConfig {
        SpringConfig::new(360.0, 38.0, 1.0)
    }

    pub fn settle() -> SpringConfig {
        SpringConfig::new(160.0, 17.0, 1.0)
    }
}

/// Duration & easing tiers (Section 5.3).
#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Control,
    Quick,
    Base,
    Entrance,
    Slow,
}

impl Motion {
    pub fn duration(self) -> Duration {
        match self {
            Self::Control => Duration::from_millis(110),
            Self::Quick => Duration::from_millis(120),
            Self::Base => Duration::from_millis(200),
            Self::Entrance => Duration::from_millis(250),
            Self::Slow => Duration::from_millis(320),
        }
    }
}

pub fn ease_out_quad(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

pub fn ease_out_expo(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2.0_f32.powf(-10.0 * t)
    }
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

/// One-dimensional spring value that steps smoothly on animation frames and respects `reduce_motion`.
#[derive(Clone, Debug)]
pub struct Sprung {
    state: SpringState,
    last_tick: Option<Instant>,
}

impl Sprung {
    pub fn new(initial: f32) -> Self {
        Self {
            state: SpringState {
                position: initial,
                velocity: 0.0,
            },
            last_tick: None,
        }
    }

    pub fn position(&self) -> f32 {
        self.state.position
    }

    pub fn velocity(&self) -> f32 {
        self.state.velocity
    }

    pub fn jump(&mut self, value: f32) {
        self.state.position = value;
        self.state.velocity = 0.0;
        self.last_tick = None;
    }

    pub fn set_velocity(&mut self, velocity: f32) {
        self.state.velocity = velocity;
    }

    pub fn add_velocity(&mut self, delta_v: f32) {
        self.state.velocity += delta_v;
    }

    /// Step toward `target`. Requests the next animation frame if not yet settled.
    pub fn follow(
        &mut self,
        target: f32,
        config: SpringConfig,
        epsilon: f32,
        window: &Window,
        cx: &App,
    ) -> f32 {
        if cx.reduce_motion() {
            self.jump(target);
            return target;
        }
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|prev| {
                now.saturating_duration_since(prev)
                    .as_secs_f32()
                    .min(STEP_STALL)
            })
            .unwrap_or(1.0 / 60.0);
        self.last_tick = Some(now);

        if config.is_settled(self.state, target, epsilon) {
            self.state.position = target;
            self.state.velocity = 0.0;
            self.last_tick = None;
            return target;
        }

        self.state = config.step(self.state, target, dt);
        if config.is_settled(self.state, target, epsilon) {
            self.state.position = target;
            self.state.velocity = 0.0;
            self.last_tick = None;
        } else {
            window.request_animation_frame();
        }
        self.state.position
    }
}

/// Instant-on / 100ms soft-out hover glow state (Section 5.4).
#[derive(Clone, Debug, Default)]
pub struct Glow {
    hovered: bool,
    left_at: Option<Instant>,
    level: f32,
}

impl Glow {
    pub fn set_hovered(&mut self, hovered: bool) {
        if hovered == self.hovered {
            return;
        }
        self.hovered = hovered;
        if hovered {
            self.level = 1.0;
            self.left_at = None;
        } else {
            self.left_at = Some(Instant::now());
        }
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn sample(&mut self, window: &Window, cx: &App) -> f32 {
        if self.hovered {
            self.level = 1.0;
            return 1.0;
        }
        if cx.reduce_motion() {
            self.level = 0.0;
            self.left_at = None;
            return 0.0;
        }
        if let Some(left_at) = self.left_at {
            let t = left_at.elapsed().as_secs_f32() / DIM_DURATION.as_secs_f32();
            if t >= 1.0 {
                self.level = 0.0;
                self.left_at = None;
            } else {
                self.level = 1.0 - ease_out_quad(t);
                window.request_animation_frame();
            }
        }
        self.level
    }
}

/// Tactile press scale spring state (Section 5.4).
#[derive(Clone, Debug)]
pub struct PressState {
    pressed: bool,
    released_early: bool,
    depth: f32,
    spring: Sprung,
}

impl PressState {
    pub fn new(depth: f32) -> Self {
        Self {
            pressed: false,
            released_early: false,
            depth,
            spring: Sprung::new(1.0),
        }
    }

    pub fn down(&mut self) {
        self.pressed = true;
        self.released_early = false;
    }

    pub fn up(&mut self) {
        if self.pressed {
            self.pressed = false;
            let progress = (1.0 - self.spring.position()) / (1.0 - self.depth).max(0.001);
            if progress < PRESS_LANDED {
                self.released_early = true;
            }
        }
    }

    pub fn cancel(&mut self) {
        self.pressed = false;
        self.released_early = false;
    }

    pub fn scale(&mut self, max_extent_px: f32, window: &Window, cx: &App) -> f32 {
        if cx.reduce_motion() {
            self.spring.jump(1.0);
            return 1.0;
        }
        let target_depth = if max_extent_px > PRESS_REACH {
            1.0 - (1.0 - self.depth) * (PRESS_REACH / max_extent_px)
        } else {
            self.depth
        };

        if self.released_early {
            let progress = (1.0 - self.spring.position()) / (1.0 - target_depth).max(0.001);
            if progress >= PRESS_LANDED {
                self.released_early = false;
            }
        }

        let (target, cfg) = if self.pressed || self.released_early {
            (target_depth, Springs::press())
        } else {
            (1.0, Springs::release())
        };

        self.spring.follow(target, cfg, 0.0005, window, cx)
    }
}

/// Smooth veil entrance (`opacity: 0->1`, `scale: 0.99->1.0`, `blur: 1.5px->0px` over 250ms).
#[derive(Clone, Debug)]
pub struct VeilEntrance {
    started_at: Instant,
}

impl Default for VeilEntrance {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
        }
    }
}

impl VeilEntrance {
    pub fn progress(&self, window: &Window, cx: &App) -> f32 {
        if cx.reduce_motion() {
            return 1.0;
        }
        let t = self.started_at.elapsed().as_secs_f32() / Motion::Entrance.duration().as_secs_f32();
        if t < 1.0 {
            window.request_animation_frame();
            ease_out_expo(t)
        } else {
            1.0
        }
    }
}

pub trait RisingExt: Styled + Sized {
    fn apply_veil(self, progress: f32) -> Self {
        let p = progress.clamp(0.0, 1.0);
        if p >= 0.999 {
            return self;
        }
        let scale = 0.99 + 0.01 * p;
        let blur_px = 1.5 * (1.0 - p);
        let el = self.opacity(p).layer_scale(scale);
        if blur_px > 0.05 {
            el.blur(px(blur_px))
        } else {
            el
        }
    }
}

impl<E: Styled + Sized> RisingExt for E {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_parameters_are_positive_and_finite() {
        for cfg in [
            Springs::press(),
            Springs::release(),
            Springs::overscroll(),
            Springs::unfold(),
        ] {
            assert!(cfg.stiffness.is_finite() && cfg.stiffness > 0.0);
            assert!(cfg.damping.is_finite() && cfg.damping > 0.0);
        }
    }

    #[test]
    fn easing_endpoints() {
        assert!((ease_out_expo(0.0) - 0.0).abs() < 1e-4);
        assert!((ease_out_expo(1.0) - 1.0).abs() < 1e-4);
        assert!((ease_out_quad(0.5) - 0.75).abs() < 1e-4);
    }
}

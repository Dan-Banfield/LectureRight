use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Refineable as _, RenderOnce, ScrollEvent, ScrollHandle, ScrollSource, Stateful,
    StatefulInteractiveElement, Styled, TouchPhase, Window, div, point, px,
};

use crate::motion::{Springs, Sprung};
use crate::theme::ActiveTheme as _;

/// Apple asymptotic rubber-band resistance constant (Section 5.5).
pub const RUBBER_C: f32 = 0.55;
pub const MIN_DIMENSION: f32 = 200.0;
const MIN_THUMB: f32 = 28.0;
const IDLE_RELEASE_MS: u64 = 120;

/// Maps raw overscroll pull `x` (signed px) to damped visual displacement (signed px).
pub fn rubber_band(x: f32, dimension: f32) -> f32 {
    let d = dimension.max(MIN_DIMENSION);
    let abs = x.abs();
    x.signum() * (abs * RUBBER_C * d) / (abs * RUBBER_C + d)
}

/// Inverse rubber-band mapping so catching a rebounding view never jumps.
pub fn unrubber_band(y: f32, dimension: f32) -> f32 {
    let d = dimension.max(MIN_DIMENSION);
    let abs = y.abs().min(d - 1.0);
    y.signum() * (abs * d) / (RUBBER_C * (d - abs))
}

/// GPUI applies finger deltas directly. On Wayland we replace only its short
/// synthetic coast; native momentum on other platforms stays untouched.
#[derive(Clone, Debug, Default)]
enum Glide {
    #[default]
    Idle,
    Tracking {
        last: Instant,
        distance: f32,
        seconds: f32,
        carry: f32,
    },
    Coasting {
        last: Instant,
        speed: f32,
    },
}

impl Glide {
    const DRAG: f32 = 4.2; // per second, ~165 ms velocity half-life
    const STOP_GAP: Duration = Duration::from_millis(55);

    fn observe(&mut self, phase: TouchPhase, dy: f32, now: Instant) {
        match phase {
            TouchPhase::Started => {
                let carry = match *self {
                    Self::Coasting { last, speed } if speed * dy >= 0.0 => {
                        speed * (-Self::DRAG * now.duration_since(last).as_secs_f32()).exp()
                    }
                    _ => 0.0,
                };
                *self = Self::Tracking {
                    last: now,
                    distance: 0.0,
                    seconds: 0.0,
                    carry,
                };
            }
            TouchPhase::Moved => {
                let Self::Tracking {
                    last,
                    distance,
                    seconds,
                    carry,
                } = self
                else {
                    return;
                };
                let gap = now.duration_since(*last);
                *last = now;
                let dt = gap.as_secs_f32();
                if gap > Self::STOP_GAP || dy * *distance < 0.0 {
                    *distance = 0.0;
                    *seconds = 0.0;
                    *carry = 0.0;
                }
                if gap <= Self::STOP_GAP {
                    // Weight recent travel and time together so batched events
                    // don't turn tiny inter-event intervals into speed spikes.
                    let weight = (-dt / 0.040).exp();
                    *distance = *distance * weight + dy;
                    *seconds = *seconds * weight + dt;
                    *carry *= (-Self::DRAG * dt).exp();
                    if dy * *carry < 0.0 {
                        *carry = 0.0;
                    }
                }
            }
            TouchPhase::Ended => {
                let Self::Tracking {
                    last,
                    distance,
                    seconds,
                    carry,
                } = std::mem::take(self)
                else {
                    return;
                };
                let speed = distance / seconds.max(0.008);
                if now.duration_since(last) <= Self::STOP_GAP && speed.abs() >= 120.0 {
                    // Only a deliberate second flick inherits speed, never a slow catch.
                    let boost = (carry * 0.65).clamp(-speed.abs(), speed.abs());
                    *self = Self::Coasting {
                        last: now,
                        speed: (speed + boost).clamp(-8000.0, 8000.0),
                    };
                }
            }
            TouchPhase::Cancelled => *self = Self::Idle,
        }
    }

    fn advance(&mut self, now: Instant, offset: f32, max: f32) -> Option<(f32, f32)> {
        let Self::Coasting { last, speed } = *self else {
            return None;
        };
        let dt = now.duration_since(last).as_secs_f32();
        // Integrate the decay exactly, independent of the display refresh rate.
        let next_speed = speed * (-Self::DRAG * dt).exp();
        let next = offset + (speed - next_speed) / Self::DRAG;
        if next >= 0.0 || next <= -max {
            *self = Self::Idle;
            return Some((next.clamp(-max, 0.0), next_speed));
        }
        *self = if next_speed.abs() < 8.0 {
            Self::Idle
        } else {
            Self::Coasting {
                last: now,
                speed: next_speed,
            }
        };
        Some((next, 0.0))
    }
}

#[derive(Clone, Debug)]
struct ElasticState {
    glide: Glide,
    raw_pull: f32,
    visual: Sprung,
    dragging: bool,
    phased: bool,
    last_event: Option<Instant>,
    velocity: f32,
    last_scroll_activity: Option<Instant>,
}

impl Default for ElasticState {
    fn default() -> Self {
        Self {
            glide: Glide::Idle,
            raw_pull: 0.0,
            visual: Sprung::new(0.0),
            dragging: false,
            phased: false,
            last_event: None,
            velocity: 0.0,
            last_scroll_activity: None,
        }
    }
}

impl ElasticState {
    fn reset_pull(&mut self) {
        self.raw_pull = 0.0;
        self.velocity = 0.0;
        self.visual.jump(0.0);
    }

    // GPUI scrolls independently of the spring. A reversal or a layout change
    // can move the viewport away from the stretched edge between events.
    fn sync_edges(&mut self, at_top: bool, at_bottom: bool) {
        let displacement = self.visual.position();
        let direction = if displacement == 0.0 {
            self.visual.velocity()
        } else {
            displacement
        };
        if (!at_top && !at_bottom)
            || (direction > 0.0 && !at_top)
            || (direction < 0.0 && !at_bottom)
        {
            self.reset_pull();
        }
    }

    fn release(&mut self, limit: f32, scale: f32) {
        self.dragging = false;
        self.raw_pull = 0.0;
        let velocity = std::mem::take(&mut self.velocity);
        self.visual
            .set_velocity(velocity.clamp(-limit, limit) * scale);
    }
}

/// Shared handle for a Sonora `Scroller` (owns GPUI `ScrollHandle` + `Elastic` overscroll state).
#[derive(Clone)]
pub struct Scrollbar {
    handle: ScrollHandle,
    elastic: Rc<RefCell<ElasticState>>,
}

impl Default for Scrollbar {
    fn default() -> Self {
        Self::new()
    }
}

impl Scrollbar {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
            elastic: Rc::new(RefCell::new(ElasticState::default())),
        }
    }

    pub fn handle(&self) -> &ScrollHandle {
        &self.handle
    }

    pub fn offset(&self) -> Point<Pixels> {
        self.handle.offset()
    }

    pub fn max_offset(&self) -> Point<Pixels> {
        self.handle.max_offset()
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.handle.bounds()
    }

    pub fn scroll_to_top(&self) {
        self.scroll_to_y(px(0.0));
    }

    pub fn scroll_to_y(&self, y: Pixels) {
        *self.elastic.borrow_mut() = ElasticState::default();
        let max_y = f32::from(self.handle.max_offset().y).max(0.0);
        let clamped = (-f32::from(y)).clamp(-max_y, 0.0);
        self.handle.set_offset(point(px(0.0), px(clamped)));
    }

    fn on_wheel(&self, event: &ScrollEvent, always_bounce: bool, window: &mut Window, cx: &App) {
        let mut st = self.elastic.borrow_mut();
        let now = Instant::now();
        st.last_scroll_activity = Some(now);
        let touchpad = cx.compositor_name() == "Wayland"
            && event.source == ScrollSource::Pointer
            && event.delta.precise();
        if touchpad && event.touch_phase == TouchPhase::Ended {
            window.stop_scroll_coast();
        }
        if !touchpad || cx.reduce_motion() {
            st.glide = Glide::Idle;
        }

        if cx.reduce_motion() {
            st.reset_pull();
            return;
        }

        let line_height = px(cx.theme().font_size * 1.6);
        let delta = event.delta.pixel_delta(line_height);
        let dy = f32::from(delta.y);
        let offset_y = f32::from(self.handle.offset().y);
        let max_y = f32::from(self.handle.max_offset().y).max(0.0);
        let viewport = f32::from(self.handle.bounds().size.height).max(MIN_DIMENSION);

        if touchpad && max_y > 0.5 {
            st.glide.observe(event.touch_phase, dy, now);
        } else {
            st.glide = Glide::Idle;
        }
        if max_y <= 0.5 && !always_bounce {
            return;
        }

        let at_top = offset_y >= -0.5;
        let at_bottom = -offset_y >= max_y - 0.5;
        st.sync_edges(at_top, at_bottom);
        let pushing_past_top = dy > 0.0 && at_top;
        let pushing_past_bottom = dy < 0.0 && at_bottom;
        let already_stretched = st.raw_pull.abs() > 0.05 || st.visual.position().abs() > 0.5;

        let dt = st
            .last_event
            .map(|prev| {
                now.saturating_duration_since(prev)
                    .as_secs_f32()
                    .clamp(0.004, 0.1)
            })
            .unwrap_or(1.0 / 60.0);
        st.last_event = Some(now);

        if event.delta.precise() {
            match event.touch_phase {
                TouchPhase::Started => {
                    st.phased = true;
                    st.dragging = true;
                    if st.visual.position().abs() > 0.25 {
                        st.raw_pull = unrubber_band(st.visual.position(), viewport);
                    }
                    st.velocity = 0.0;
                }
                TouchPhase::Moved => {
                    if !st.phased {
                        st.dragging = true;
                    }
                    if st.dragging {
                        if pushing_past_top || pushing_past_bottom || already_stretched {
                            let next_pull = st.raw_pull + dy;
                            // Reversing across zero hands control back to normal scrolling.
                            if st.raw_pull != 0.0 && next_pull.signum() != st.raw_pull.signum() {
                                st.reset_pull();
                            } else {
                                st.raw_pull = next_pull;
                                let mapped = rubber_band(st.raw_pull, viewport);
                                st.visual.jump(mapped);
                                st.velocity = (dy / dt).clamp(-2500.0, 2500.0);
                            }
                            window.refresh();
                        }
                    } else if pushing_past_top || pushing_past_bottom {
                        // Ballistic momentum bounce after fingers lifted.
                        let impulse = (dy / dt * 0.35).clamp(-1200.0, 1200.0);
                        let cap = viewport * 0.15;
                        if st.visual.position().abs() < cap {
                            st.visual.add_velocity(impulse * 0.25);
                            window.refresh();
                        }
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if st.raw_pull != 0.0 || st.visual.position() != 0.0 {
                        st.glide = Glide::Idle;
                    }
                    st.release(2500.0, 0.35);
                    window.refresh();
                }
            }
        } else if pushing_past_top || pushing_past_bottom {
            // Discrete mouse wheel: short capped elastic nudge that immediately springs back.
            let sign = dy.signum();
            if st.visual.position().abs() < 44.0 {
                st.visual.add_velocity(sign * 340.0);
                window.refresh();
            }
        }
    }

    fn step_elastic(&self, window: &Window, cx: &App) -> Pixels {
        let mut st = self.elastic.borrow_mut();
        if cx.reduce_motion() {
            st.glide = Glide::Idle;
            st.reset_pull();
            return px(0.0);
        }
        let mut offset = f32::from(self.offset().y);
        let max = f32::from(self.max_offset().y).max(0.0);
        let now = Instant::now();
        if let Some((next, impact)) = st.glide.advance(now, offset, max) {
            offset = next;
            self.handle.set_offset(point(self.offset().x, px(next)));
            st.last_scroll_activity = Some(now);
            if impact != 0.0 {
                st.visual
                    .set_velocity((impact * 0.35).clamp(-1200.0, 1200.0));
            } else {
                window.request_animation_frame();
            }
        }
        let at_top = offset >= -0.5;
        let at_bottom = -offset >= max - 0.5;
        st.sync_edges(at_top, at_bottom);
        if !at_top && !at_bottom {
            return px(0.0);
        }

        // Unphased precision touchpads (common on Linux): release after 120ms idle.
        if st.dragging && !st.phased {
            if let Some(last) = st.last_event {
                if last.elapsed() >= Duration::from_millis(IDLE_RELEASE_MS) {
                    st.release(1800.0, 0.25);
                } else {
                    window.request_animation_frame();
                }
            }
        }

        if st.dragging {
            return px(st.visual.position());
        }

        st.visual
            .follow(0.0, Springs::overscroll(), 0.15, window, cx);
        // A fast release can carry the spring through zero.
        st.sync_edges(at_top, at_bottom);
        let pos = st.visual.position();
        if pos.abs() < 0.05 { px(0.0) } else { px(pos) }
    }

    fn thumb_alpha(&self, window: &Window, cx: &App) -> f32 {
        let st = self.elastic.borrow();
        let Some(active) = st.last_scroll_activity else {
            return 0.0;
        };
        let elapsed = active.elapsed().as_secs_f32();
        if elapsed < 0.85 {
            if !cx.reduce_motion() {
                window.request_animation_frame();
            }
            0.55
        } else if elapsed < 1.25 {
            if !cx.reduce_motion() {
                window.request_animation_frame();
            }
            0.55 * (1.0 - (elapsed - 0.85) / 0.40)
        } else {
            0.0
        }
    }
}

/// Sonora scrollable container with Apple-style elastic overscroll & subtle overlay thumb.
#[derive(IntoElement)]
pub struct Scroller {
    id: ElementId,
    base: Stateful<gpui::Div>,
    bar: Scrollbar,
    always_bounce: bool,
    children: Vec<AnyElement>,
}

impl Scroller {
    pub fn new(id: impl Into<ElementId>, bar: &Scrollbar) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            bar: bar.clone(),
            always_bounce: true,
            children: Vec::new(),
        }
    }

    pub fn always_bounce(mut self, bounce: bool) -> Self {
        self.always_bounce = bounce;
        self
    }
}

impl Styled for Scroller {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Scroller {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Scroller {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let overrides = std::mem::take(self.base.style());
        let elastic_y = self.bar.step_elastic(window, cx);
        let thumb_alpha = self.bar.thumb_alpha(window, cx);

        let bar_for_wheel = self.bar.clone();
        let bar_for_click = self.bar.clone();
        let always_bounce = self.always_bounce;

        // Compute overlay scrollbar thumb geometry with boundary compression (Section 5.5).
        let viewport_h = f32::from(self.bar.bounds().size.height);
        let max_y = f32::from(self.bar.max_offset().y).max(0.0);
        let scroll_y = (-f32::from(self.bar.offset().y)).clamp(0.0, max_y);
        let elastic_f = f32::from(elastic_y);

        let thumb = if viewport_h > 40.0 && max_y > 1.0 && thumb_alpha > 0.01 {
            let content_h = viewport_h + max_y;
            let track_pad = 6.0;
            let track_h = (viewport_h - track_pad * 2.0).max(20.0);
            let base_len = (track_h * (viewport_h / content_h)).max(MIN_THUMB);
            let compressed_len = if elastic_f.abs() > 0.1 {
                (base_len * viewport_h / (viewport_h + elastic_f.abs() * 2.5)).max(MIN_THUMB * 0.5)
            } else {
                base_len
            };
            let travel = (track_h - compressed_len).max(0.0);
            let top = if elastic_f > 0.1 {
                track_pad
            } else if elastic_f < -0.1 {
                track_pad + travel
            } else {
                track_pad + travel * (scroll_y / max_y)
            };
            Some((top, compressed_len, thumb_alpha))
        } else {
            None
        };

        let inner_id = (self.id.clone(), "scroll-inner");
        let thumb_color = cx.theme().muted_foreground;

        let scroll_surface = div()
            .id(inner_id)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(self.bar.handle())
            .capture_any_mouse_down(move |_, _, _| {
                bar_for_click.elastic.borrow_mut().glide = Glide::Idle;
            })
            .on_scroll(move |event, window, cx| {
                bar_for_wheel.on_wheel(event, always_bounce, window, cx);
            })
            .child(
                div()
                    .w_full()
                    .when(elastic_f.abs() > 0.05, |el| {
                        el.layer_translate(point(px(0.0), elastic_y))
                    })
                    .children(self.children),
            );

        let mut outer = self
            .base
            .relative()
            .overflow_hidden()
            .size_full()
            .child(scroll_surface)
            .when_some(thumb, |el, (top, height, alpha)| {
                el.child(
                    div()
                        .absolute()
                        .right(px(3.0))
                        .top(px(top))
                        .w(px(4.0))
                        .h(px(height))
                        .rounded(px(999.0))
                        .bg(thumb_color.opacity(alpha)),
                )
            });

        outer.style().refine(&overrides);
        outer
    }
}

use gpui::prelude::FluentBuilder as _;

#[cfg(test)]
mod tests {
    use super::*;

    fn flick(glide: &mut Glide, start: Instant, delta: f32) -> Instant {
        glide.observe(TouchPhase::Started, delta, start);
        let mut now = start;
        for _ in 0..5 {
            now += Duration::from_millis(10);
            glide.observe(TouchPhase::Moved, delta, now);
        }
        glide.observe(TouchPhase::Ended, 0.0, now);
        now
    }

    #[test]
    fn gentle_flick_glides_the_same_distance_at_different_frame_rates() {
        let mut glide = Glide::Idle;
        let release = flick(&mut glide, Instant::now(), -5.0);
        let mut offset = -100.0;
        let mut single_frame = glide.clone();
        for ms in (8..=240).step_by(8) {
            let (next, impact) = glide
                .advance(release + Duration::from_millis(ms), offset, 1000.0)
                .unwrap();
            assert!(next < offset);
            assert_eq!(impact, 0.0);
            offset = next;
        }
        let (expected, _) = single_frame
            .advance(release + Duration::from_millis(240), -100.0, 1000.0)
            .unwrap();
        assert!((expected - offset).abs() < 0.01);
        assert!(offset < -170.0);
    }

    #[test]
    fn successive_flicks_carry_speed_but_reversals_do_not() {
        let mut glide = Glide::Idle;
        let release = flick(&mut glide, Instant::now(), -20.0);
        let next = release + Duration::from_millis(90);
        let mut reversed = glide.clone();
        flick(&mut glide, next, -20.0);
        flick(&mut reversed, next, 20.0);
        assert!(matches!(glide, Glide::Coasting { speed, .. } if speed < -2400.0));
        assert!(matches!(reversed, Glide::Coasting { speed, .. } if (speed - 2000.0).abs() < 0.1));
    }

    #[test]
    fn catching_and_holding_stops_a_glide() {
        let mut glide = Glide::Idle;
        let release = flick(&mut glide, Instant::now(), -20.0);
        glide.observe(TouchPhase::Started, -2.0, release);
        glide.observe(
            TouchPhase::Moved,
            -10.0,
            release + Duration::from_millis(10),
        );
        glide.observe(TouchPhase::Ended, 0.0, release + Duration::from_millis(100));
        assert!(matches!(glide, Glide::Idle));
    }

    #[test]
    fn fast_glide_transfers_one_impulse_to_the_edge() {
        let mut glide = Glide::Idle;
        let release = flick(&mut glide, Instant::now(), -45.0);
        let now = release + Duration::from_millis(16);
        let (offset, impact) = glide.advance(now, -990.0, 1000.0).unwrap();
        assert_eq!(offset, -1000.0);
        assert!(impact < 0.0);
        assert!(glide.advance(now, offset, 1000.0).is_none());
    }

    #[test]
    fn leaving_edge_cancels_pull_and_idle_release_velocity() {
        let mut state = ElasticState {
            dragging: true,
            raw_pull: -80.0,
            velocity: -1500.0,
            visual: Sprung::new(-40.0),
            ..Default::default()
        };
        state.sync_edges(false, true);
        assert_eq!(state.visual.position(), -40.0);
        state.sync_edges(false, false);
        assert_eq!(state.raw_pull, 0.0);
        assert_eq!(state.visual.position(), 0.0);
        state.release(1800.0, 0.25);
        assert_eq!(state.visual.velocity(), 0.0);
    }

    #[test]
    fn wheel_impulse_cannot_follow_scroll_to_opposite_edge() {
        let mut state = ElasticState::default();
        state.visual.add_velocity(340.0);
        state.sync_edges(true, false);
        assert_eq!(state.visual.velocity(), 340.0);
        state.sync_edges(false, true);
        assert_eq!(state.visual.velocity(), 0.0);
    }

    #[test]
    fn rubber_band_is_monotonic_and_bounded() {
        let d = 600.0;
        let y1 = rubber_band(50.0, d);
        let y2 = rubber_band(200.0, d);
        let y3 = rubber_band(5000.0, d);
        assert!(y1 > 0.0 && y1 < y2 && y2 < y3 && y3 < d);
        assert_eq!(rubber_band(-100.0, d), -rubber_band(100.0, d));
    }

    #[test]
    fn unrubber_band_inverts_rubber_band() {
        let d = 500.0;
        for pull in [-320.0, -45.0, 0.0, 25.0, 180.0, 600.0] {
            let y = rubber_band(pull, d);
            let roundtrip = unrubber_band(y, d);
            assert!(
                (roundtrip - pull).abs() < 1e-2,
                "pull={pull}, y={y}, roundtrip={roundtrip}"
            );
        }
    }
}

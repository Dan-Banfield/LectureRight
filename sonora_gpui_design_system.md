# GPUI Design System Specification (Sonora Design Language)

> **Purpose:** Feed this document to an AI coding agent alongside your application specification. It distills the visual identity, GPUI architecture, token system, reusable component blueprints, and physics-based motion language of [`sonorahq/sonora`](https://github.com/sonorahq/sonora) into a domain-agnostic design system you can apply to any desktop app.

---

## 1. Visual Identity & Design Philosophy

Sonora's UI feels native, tactile, and calm because of six interlocking principles:

1. **Monochrome-first, high-contrast neutrality:** Surfaces are built from deep charcoal/obsidian (`#0b0b0b` / `#070707` in dark mode) or crisp paper (`#fafafa` / `#ededed` in light mode) with hairline translucent borders (`rgba(0x50505066)`). Color is reserved for semantic status, active selection, or an optional adaptive accent tint—never loud decorative chrome.
2. **Translucent interactive layers, not opaque slabs:** Hover (`secondary_hover`, `table_hover`), press (`secondary_active`), and active navigation (`sidebar_accent`) fills are semi-transparent tints. They shade whatever lies beneath them (flat surfaces, frosted glass, or artwork) rather than replacing it, preserving depth and contrast everywhere.
3. **Concentric geometry:** Every nested container calculates its inner corner radius from its parent's radius minus padding and border (`tucked()`), snapped to device pixels. Corners never bulge or clash.
4. **Fluid, proportional density:** A single configurable base font size (`14px` default) drives both the typography scale and control heights. Compact/Regular/Spacious row density scales tabular lists cleanly without breaking layout proportions.
5. **Physical, restrained motion:** Controls respond immediately on pointer down (`PRESS` spring) and bounce back subtly on release (`RELEASE` spring). Hover highlights turn **on instantly** and **fade out** over `100ms` (`Glow`). Floating surfaces rise out of a faint blur (`1.5px`) and tiny scale (`0.99 → 1.0`) over `250ms` (`ease_out_expo`), and reverse smoothly when dismissed.
6. **Strict separation of design system and domain:** All tokens, layout primitives, motion utilities, and reusable widgets live in a domain-agnostic `crates/ui` crate that depends **only** on `gpui` (plus optional icons/i18n). App-specific chrome and screens live in `crates/views` and compose `crates/ui`.

---

## 2. GPUI Architecture & Engineering Conventions

### 2.1 Crate Boundaries
Keep the UI layer strictly decoupled from business logic and state:
- `crates/ui`: Theme, metrics, responsive `Room` ladder, glass traits, motion/springs, and all reusable elements. Zero knowledge of app models or async state.
- `crates/views`: App shells (window chrome, sidebars, title bar), shared composite layouts (e.g. `Page`), and domain screens.
- `crates/state`: GPUI `Entity` models and async orchestration.

### 2.2 Standard GPUI Element Pattern
Every reusable UI primitive in `crates/ui` follows the exact same shape:
- Struct annotated with `#[derive(IntoElement)]` holding `id: ElementId` (if interactive/stateful), `base: Stateful<Div>` (or `Div`), and typed option fields.
- `#[track_caller] pub fn new(...)` takes **only** what the element cannot exist without (usually `id`, plus required label/value). Every option is a chainable builder method.
- Implement `Styled` (and `InteractiveElement` / `StatefulInteractiveElement` where applicable) by delegating to `self.base`.
- In `RenderOnce::render`, extract caller style overrides first, apply defaults, then re-apply caller overrides last so callers always win:

```rust
let overrides = std::mem::take(base.style());
let mut el = base
    .flex()
    .items_center()
    .rounded(theme.radius)
    .bg(theme.secondary);
el.style().refine(&overrides);
```

- **Ephemeral per-element state** (hover glow, press spring, toggle transition, scroll rail) lives in `window.use_keyed_state((id.clone(), "kind"), cx, |_, _| ...)` rather than forcing parent views to hold animation state.
- **Persistent state** (text inputs, tables, modals, popovers) lives in GPUI `Entity<T>` or lightweight `Rc<Cell<_>>` handles (e.g. `Popovers`).
- **Render style:** Prefer `.when()`, `.when_some()`, `.when_else()`, and `.map()` over `if/else` mutation chains. Import traits anonymously (`use ui::ActiveTheme as _;`).

### 2.3 `sonorahq/gpui` Fork Capabilities
This project depends directly on the [`sonorahq/gpui`](https://github.com/sonorahq/gpui) fork (pinning `gpui` and `gpui_platform` to the same git `rev` in `[workspace.dependencies]`). Treat the following fork APIs as first-class primitives throughout `crates/ui`:

- **Frosted glass & backdrop effects:** `.backdrop_blur(px)`, `.backdrop_saturate(f32)`, `.backdrop_tint(color, amount)`, `.fade_edges(top, bottom)`
- **GPU compositor transforms & filters:** `.layer_scale(f32)`, `.layer_translate(Point<Pixels>)`, `.blur(Pixels)`, `.pixel_snap(bool)`
- **Exit animations (`Linger`):** `window.with_paint_span(span, bounds, ...)`, `window.span_painted(span)`, `window.rendered_span(span)`, `window.replay_span(span, fade)`, `window.with_filter(bounds, LayerFilter, reach, ...)`
- **Built-in physics & motion:** `SpringConfig`, `SpringState`, `cx.reduce_motion()`, `cx.set_reduce_motion(bool)`
- **Accessibility tree:** `.role(gpui::accesskit::Role::...)`, `.aria_label(...)`, `.aria_description(...)`, `.aria_toggled(...)`, `.aria_expanded(...)`, `.aria_selected(...)`
- **Rich scroll input:** `ScrollEvent` with `event.delta.precise()`, `event.delta.pixel_delta(line_height)`, and `event.touch_phase` (`TouchPhase::Started | Moved | Ended | Cancelled`)

---

## 3. Color & Theme System

### 3.1 Global Access & Scoped Overrides
- Store `Theme` as a GPUI `Global` and expose `pub trait ActiveTheme { fn theme(&self) -> &Theme; }` on `App`.
- **Rule:** Never hardcode hex colors, border radii, or text sizes in views. Always read `cx.theme()` and `cx.theme().metrics`.
- Include a `Themed::new(theme, child)` wrapper element that swaps `cx.global_mut::<Theme>()` during `request_layout`, `prepaint`, and `paint` (restoring it afterwards) so a preview card or isolated panel can render in a different theme without affecting the window.

### 3.2 Base Palettes (`Theme::dark()` & `Theme::light()`)

| Token | Dark Value | Light Value | Semantic Role |
|---|---|---|---|
| `background` | `#0b0b0b` | `#fafafa` | Primary page canvas |
| `foreground` | `#fafafa` | `#171717` | Primary text and active icons |
| `muted` | `#262626` | `#e5e5e5` | Skeletons, unchecked switch/checkbox tracks, badges |
| `muted_foreground` | `#919191` | `#5e5e5e` | Secondary text, captions, inactive icons (guarded to ≥ 4.5:1 WCAG) |
| `border` | `#50505066` | `#9b9b9b66` | Hairline `1px` borders on inputs, cards, outline buttons, popovers |
| `secondary` | `#171717` | `#f5f5f5` | Subtle elevated surfaces (segmented bar, keycaps, secondary buttons) |
| `secondary_hover` | `#36363666` | `#d5d5d566` | Translucent hover fill for buttons & controls |
| `secondary_active` | `#4d4d4d66` | `#b7b7b766` | Translucent active/pressed fill |
| `primary` | `#fafafa` | `#171717` | High-emphasis CTA fill, checked switch/checkbox fill |
| `primary_foreground` | `#171717` | `#fafafa` | Text/icon on `primary` |
| `primary_hover` | `#e5e5e5b3` | `#262626b3` | Hover fill for primary buttons |
| `danger` | `#7f1d1d` | `#b91c1c` | Destructive action button fill |
| `danger_foreground` | `#fef2f2` | `#fef2f2` | Text/icon on `danger` |
| `danger_hover` | `#8b2020b3` | `#991b1bc1` | Hover fill for destructive buttons |
| `popover` | `#141414` | `#ffffff` | Menus, modals, tooltips, toasts, floating bars |
| `popover_foreground` | `#fafafa` | `#171717` | Text inside raised surfaces |
| `overlay` | `#0000008c` | `#0000008c` | Modal scrim / media hover veil |
| `overlay_foreground` | `#fafafa` | `#fafafa` | Text/glyph over `overlay` |
| `selection` | `#1d4ed8` | `#2563eb` | Text selection & focus accent |
| `progress_bar` | `#f5f5f5` | `#262626` | Progress/scrubber filled track |
| `sidebar` | `#070707` | `#ededed` | Recessed sidebar surface (darker than `background`) |
| `sidebar_accent` | `#50505066` | `#cdcdcd66` | Active sidebar item fill |
| `sidebar_border` | `#181818` | `#e4e4e4` | Hairline divider between sidebar and main content |
| `title_bar_border` | `#262626` | `#d4d4d4` | Hairline divider under title bar |
| `table_head` | `#171717cc` | `#f5f5f5e6` | Sticky table header background |
| `table_head_foreground` | `#8a8a8a` | `#666666` | Table header labels |
| `table_row_border` | `#262626b3` | `#d4d4d4b3` | Subtle horizontal row dividers |
| `table_hover` | `#50505033` | `#cdcdcd33` | Shared row/card/sidebar hover fill (half alpha of `sidebar_accent`) |
| `table_active` | `#1e40af33` | `#2563eb1f` | Selected table row fill |
| `table_active_border` | `#1d4ed8` | `#2563eb` | Selected row accent edge |
| `status_error` | `#ff6369` | `#dc2626` | Error icons/indicators |
| `status_success` | `#4ade80` | `#16a34a` | Success icons/indicators |
| `status_warning` | `#fbbf24` | `#d97706` | Warning icons/indicators |
| `status_info` | `#60a5fa` | `#2563eb` | Info icons/indicators |

### 3.3 Adaptive Tinting, WCAG Guard & Animated Theme Switching
- **Tint washing (`Theme::tinted(tint)`):** Applies a hue across surfaces (`strength = 0.5`), borders (`0.4`), and text (`0.12`), clamping wash saturation to `0.7` and keeping original lightness. Accents clamp saturation to `[0.6, 0.85]` with lightness `0.72` (dark) / `0.42` (light).
- **Automatic contrast guard (`readable_muted`):** After tinting, iteratively nudges `muted_foreground.l` by `±0.005` until WCAG contrast ratio is `≥ 4.5` against `background`, `popover`, `sidebar`, and all interactive fills blended over them.
- **Smooth theme crossfade (`Theme::fade`):** Interpolates all color tokens linearly in RGBA over `320ms` (`1 - (1 - t)^3` ease-out) at 60Hz (`16.67ms` tick), while adopting target metrics (`radius`, `font_size`) immediately.

### 3.4 Frosted Glass Materials (`Glass` Trait)
Three distinct glass tiers, all gated by a user-configurable `blur` setting (falling back to crisp opaque fills when disabled):
- **Subtle glass (`.glass(cx)`):** `popover.opacity(0.20)` + `backdrop_blur(8px)` — floating pills and controls over rich content.
- **Popover surface (`.popover_surface(cx)`):** `popover.opacity(0.82)` + `backdrop_blur(8px)` (or opaque `popover` when blur off) — context menus, dropdowns, floating panels.
- **Sticky bar surface (`.bar_surface(cx)`):** `backdrop_blur(18px)` + `backdrop_saturate(1.8)` + `backdrop_tint(popover, 0.70)` — persistent toolbars, sticky headers, and floating islands over scrolling content.

---

## 4. Typography, Metrics & Responsive Layout

### 4.1 Typography
- **Font family:** `Inter` (`Regular`, `Medium`, `SemiBold`, `Bold`, `Italic`) embedded in `assets/fonts/`.
- **Tabular numerals:** Always apply OpenType `tnum` (`tabular()`) to timestamps, counters, table indices, metrics, and progress percentages so digits never jitter horizontally as values update.
- **Line height:** `LEADING = 1.25` default; tight stacked titles use `STACKED_LEADING`.
- **Type Scale (`Text` enum, multiplied by `theme.font_size` — default `14px`, rounded to whole pixels):**

| Step | Ratio | At `14px` base | Typical Usage |
|---|---:|---:|---|
| `Text::Tiny` | `0.77` | `11px` | Badges, compact `Kbd` hints, micro-captions |
| `Text::Small` | `0.85` | `12px` | Card subtitles, metadata, table headers, checkboxes, tooltips |
| `Text::Label` | `0.92` | `13px` | Option card labels, secondary UI labels |
| `Text::Body` | `1.00` | `14px` | Default UI copy, buttons, inputs, list titles |
| `Text::Heading` | `1.15` | `16px` | Modal titles, section headers |
| `Text::Large` | `1.38` | `19px` | Page subheadings |
| `Text::Title` | `1.69` | `24px` | Page titles |
| `Text::Display` | `2.15` | `30px` | Hero display headlines |

### 4.2 Corner Radius & Concentric Nesting
- **Presets (`Rounding`):** `Square (0px)`, `Subtle (6px, default)`, `Rounded (10px)`, `Round (20px)`.
- **Large surfaces (modals, toasts):** Scale `theme.radius * 2.0` capped at `Rounded * 2.0` (`20px`) so dialogs feel proportionate without bulging.
- **Concentric inner corners (`tucked(radius, window)`):** For items nested with `p_1` (`0.25rem`) inside a `1px`-bordered container:
  ```rust
  inset = pixel_snap(rem * 0.25) + pixel_snap(1px)
  inner_radius = (outer_radius - inset).max(0px)
  ```

### 4.3 Scaling Metrics (`Metrics`)
Calculated from `base` font size (`DESIGN = 14px`) and `RowSize` (`Compact = 1.0`, `Regular = 1.1`, `Spacious = 1.2`). Controls use `roomy(min_px, lines)` so they stay crisp at default size and only grow when larger text requires it:

| Metric | Formula / Default (`14px`) | Usage |
|---|---|---|
| `pad` | `8px` | Base spacing unit (`pad / 2 = 4px`, `pad * 2 = 16px`) |
| `inset` | `24px` | Page horizontal padding, modal interior padding |
| `control_small` | `max(26px, text * 1.7)` | Small buttons, segmented tabs, switch/checkbox basis |
| `control` | `max(32px, text * 2.0)` | Standard buttons, toolbar controls |
| `field` | `max(36px, text * 2.6)` | Text inputs, large dialog action buttons |
| `title_bar` | `max(36px, text * 2.4)` | Custom window title bar height |
| `row` / `list_row` | `42px` / `52px` | Standard rows / media-rich list rows |
| `table_row` | `42px * row_size.scale() * (text / 14)` | Table rows (scales both down and up with text size) |
| `page` | `1280px` | Max centered page width (extra width becomes balanced side margins) |

### 4.4 Responsive Layout Ladder (`Room`)
Never write ad-hoc pixel breakpoints in views. Classify available **content** width (not raw window width) with `Room::of(width)` and guard jitter with `Steady` (ignores `< 0.5px` float noise):

| `Room` Step | Minimum Width | Typical Adaptation |
|---|---:|---|
| `Room::Tight` | `0px` | Single-column, minimal chrome, hide secondary actions |
| `Room::Snug` | `420px` | Compact two-column grids, stacked headers |
| `Room::Roomy` | `620px` | Full toolbar actions, inline metadata columns |
| `Room::Wide` | `740px` | Multi-column grids, persistent sidebars |
| `Room::Vast` | `1180px` | Dual sidebars, expanded table columns |
| `Room::Grand` | `1440px` | Centered `1280px` page with framed tables & generous margins |

---

## 5. Motion & Animation System

### 5.1 Core Principles
- **Respect `reduce_motion` (`Stillness`)** everywhere: springs snap immediately to target, fades skip directly to endpoints, pulsing skeletons hold still.
- **Global `Pace` multiplier:** `Slow (1.6x)`, `Base (1.0x)`, `Quick (0.6x)` scales duration-based transitions (except `Control` toggles which stay snappy at `110ms`).
- **Clamp frame timesteps** to `64ms` (`STEP_STALL`) so a stall or window unhide resumes motion smoothly instead of jumping.
- **Move through layout when possible** so text and borders snap back onto the pixel grid once settled.

### 5.2 Spring Presets (`Springs`)
Springs are authored intuitively via `spring(duration_secs, bounce)` where `omega = TAU / duration`, `stiffness = omega * omega`, and `damping = 2.0 * (1.0 - bounce) * omega` (`bounce = 0.0` is critically damped, no overshoot):

| Preset | Parameters | Behavior & Usage |
|---|---|---|
| `Springs::PRESS` | `spring(0.10, 0.0)` | Ultra-snappy press-down shrink, zero lag behind pointer |
| `Springs::RELEASE` | `spring(0.25, 0.15)` | Tactile spring-back on button/card release & icon pop-in (subtle 15% bounce) |
| `Springs::RESIZE` | `spring(0.18, 0.0)` | Smooth button width resize when label changes |
| `Springs::SWAP_IN` / `SWAP_OUT` | `spring(0.30, 0.0)` / `spring(0.24, 0.0)` | Icon swap cross-scale |
| `Springs::UNFOLD` | `spring(0.33, 0.20)` | Expanding search fields / collapsible drawers with lively overshoot |
| `Springs::REORDER` | `spring(0.26, 0.0)` | List/grid items sliding aside during drag-and-drop |
| `Springs::FLIGHT` | `spring(0.42, 0.0)` | Shared-element layout flight across views |
| `Springs::OVERSCROLL` | `spring(0.38, 0.0)` | Critically damped Apple-style elastic snap-back when releasing an overscrolled view (zero oscillation) |
| `Springs::RESPONSIVE` | `k=360, c=38, m=1` | Fast, nearly critically damped UI state transitions |
| `Springs::SETTLE` | `k=160, c=17, m=1` | Soft overshoot settle for rotating/spinning icons |

### 5.3 Duration & Easing Tiers (`Motion`)
- `Motion::Control`: `110ms`, `ease_in_out` — switches, checkboxes, micro-state flips (unscaled by pace).
- `Motion::Quick`: `120ms`, `ease_out_quint` — fast UI reveals.
- `Motion::Base`: `200ms`, `ease_in_out` — standard transitions, sidebar slides, tab fade edges.
- `Motion::Slow`: `320ms`, `ease_out_quint` — theme crossfades, major layout shifts.
- **Entrance curve:** `250ms` (`Base + 50ms`) with `ease_out_expo` (`cubic-bezier(0.16, 1.0, 0.3, 1.0)`).

### 5.4 Signature Interaction Recipes

1. **Tactile Press (`Pressing::pressing`):**
   - Shrinks on `MouseDown` via `layer_scale` to `PRESS_SCALE = 0.96` (buttons) or `PRESS_SCALE_CARD = 0.975` (cards).
   - **Reach-normalized:** For elements wider/taller than `PRESS_REACH = 120px`, scales down proportionally (`1 - (1 - depth) * (120 / length)`) so wide buttons move their edges by the same pixel distance as small icon buttons.
   - Guarantees a quick click still reaches `85%` (`PRESS_LANDED`) of press depth before springing back with `Springs::RELEASE`. Cancels on drag, pointer exit, or window blur.

2. **Instant-On / Soft-Out Hover (`Glow` / `Glowing`):**
   - On pointer enter, highlight jumps immediately to `1.0` (feels zero-latency).
   - On pointer leave, fades back to `0.0` over `100ms` (`DIM`) with `ease_out_quad`.
   - Uses alpha-weighted `crossfade` so translucent hover colors never muddy mid-transition.

3. **Veil Entrances & Exits (`Rising`, `Veiled`, `Linger`):**
   - Modals, popovers, menus, and screen swaps enter over `250ms` (`ease_out_expo`) from `opacity: 0 → 1`, `scale: 0.99 → 1.0`, `blur: 1.5px → 0px`.
   - On dismiss, `Linger` replays the last painted frame in reverse over the same `250ms` curve so floating surfaces never abruptly pop out of existence.
   - *Note:* Frosted backdrops (`frost_under`) fade opacity as a sibling behind the rising content so backdrop blur is never dropped inside a filtered layer.

4. **Staggered List Reveals (`Cascade`) & Spring Height (`Unfold`):**
   - `Cascade` tracks row keys across frames so only **newly appearing** rows animate: `18ms` stagger per row, rising `12px` out of a `10px` blur over `220ms` (`ease_out_cubic`).
   - `Unfold` measures its content height via an invisible `canvas` overlay and springs its container height (`spring(0.22, 0.04)`) with `overflow_hidden()` so dynamic lists grow/shrink without layout jumps.

5. **Shared-Element Transitions (`Flight`):**
   - Tag a source element with `.seen_as("key")` and a destination element with `.lands_from("key")`. On mount, `Flight` springs `(x, y, scale)` from the last recorded bounds to the new layout bounds (and adjusts corner radius smoothly via `Zoom::radius`).

6. **Synced Skeletons (`Skeleton`):**
   - Pulses opacity `0.4 → 0.7` over `1400ms` at a throttled `30Hz` on a shared synced clock (`repeat_synced()`), so a grid of 20 skeletons wakes the renderer once per frame rather than 20 times.

### 5.5 Apple-Style Elastic Overscroll (`Elastic`)
Every scrollable view in the app must feel physically tethered at its top and bottom (and horizontal rail) boundaries, matching macOS `NSScrollView` / iOS `UIScrollView` rubber-banding.

Because GPUI's `ScrollHandle` clamps scroll offsets to `[-max_offset, 0]`, implement elastic overscroll as a **compositor-layer translation** inside the shared `Scroller` / `Scrollbar` primitive rather than fighting `ScrollHandle` clamping:

#### 1. Rubber-Band Resistance Curve
Use Apple's asymptotic rubber-band formula with resistance constant `C = 0.55` and viewport dimension `d = viewport_size.max(200px)`:

```rust
const RUBBER_C: f32 = 0.55;
const MIN_DIMENSION: f32 = 200.0;

/// Maps raw overscroll pull `x` (signed px) to damped visual displacement (signed px).
fn rubber_band(x: f32, dimension: f32) -> f32 {
    let d = dimension.max(MIN_DIMENSION);
    let abs = x.abs();
    x.signum() * (abs * RUBBER_C * d) / (abs * RUBBER_C + d)
}

/// Inverse mapping, used to resume pulling seamlessly if the user catches a view mid-rebound.
fn unrubber_band(y: f32, dimension: f32) -> f32 {
    let d = dimension.max(MIN_DIMENSION);
    let abs = y.abs().min(d - 1.0);
    y.signum() * (abs * d) / (RUBBER_C * (d - abs))
}
```

#### 2. Input State Machine (Trackpad, Momentum, and Mouse Wheel)
Track an `Elastic` struct inside `Scrollbar` (or keyed per `Scroller`) with `raw_pull: f32`, `visual: Sprung`, `dragging: bool`, `phased: bool`, `last_event: Option<Instant>`, and `velocity: f32`:

- **At-boundary detection:** On each `ScrollEvent`, compute the pixel delta (`event.delta.pixel_delta(line_height)`). A scroll delta is *overscrolling* when:
  - Pulling down (`delta.y > 0`) while already at the top (`scroll.offset().y >= -0.5px`), or
  - Pulling up (`delta.y < 0`) while already at the bottom (`-scroll.offset().y >= max_offset.y - 0.5px`), or
  - Already stretched (`raw_pull != 0.0`) — in which case reversing direction **unwinds `raw_pull` first** before normal scrolling resumes, keeping the content locked 1:1 to the fingers.
- **Precision trackpad (`event.delta.precise() == true`):**
  - On `TouchPhase::Started`: set `phased = true`, `dragging = true`. If the view is mid-rebound (`visual.position() != 0`), seed `raw_pull = unrubber_band(visual.position(), viewport)` so catching a rebounding view never jumps.
  - On `TouchPhase::Moved`: accumulate excess delta into `raw_pull`, update `visual.jump(rubber_band(raw_pull, viewport))`, and record instantaneous velocity (`delta / dt`).
  - On `TouchPhase::Ended | TouchPhase::Cancelled`: set `dragging = false`, seed `visual.set_velocity(velocity.clamp(-2500., 2500.))`, and let `visual.follow(0.0, Springs::OVERSCROLL, 0.05, window, cx)` spring smoothly back to `0.0`.
  - **Ballistic momentum bounce:** If a fast trackpad fling hits a boundary *after* `TouchPhase::Ended` (no fingers down), inject a damped boundary impulse into `visual` (velocity scaled by `0.35`, peak displacement capped at `0.15 * viewport`) so fast flings softly kiss the edge and snap back instead of dead-stopping.
  - **Unphased precision touchpads (Linux/Windows):** Mirror Sonora's `Swipe` idle-timeout pattern: if `TouchPhase::Started` was never seen (`!phased`), schedule a `120ms` idle check; if no new `ScrollEvent` arrives within `120ms`, set `dragging = false` and release into `Springs::OVERSCROLL`.
- **Discrete mouse wheel (`event.delta.precise() == false`):**
  - Never allow endless wheel clicks to stretch a page off-screen. When a discrete notch hits a clamped boundary, inject a short, capped elastic nudge impulse into `visual` (`±16px` equivalent velocity, capped at `±44px` displacement) that immediately springs back via `Springs::OVERSCROLL`.

#### 3. Rendering, Scrollbar Compression & Rules
- **Compositor-only shift:** Combine `elastic_offset` with `Glide`'s `presentation` offset and apply it via `.layer_translate(presentation + elastic_offset)` on the inner scrolling surface of `Scroller`. Never mutate layout margins/padding during overscroll—this keeps overscroll at 120fps+, avoids text re-shaping, and snaps back to crisp whole pixels at rest (`elastic_offset == 0`).
- **Clipping & pinned chrome:** The outer `Scroller` wrapper keeps `.overflow_hidden()`, so pulling past an edge reveals clean `theme.background` without bleeding over title bars or footers, while `.overlay(...)` (sticky headers, floating pills) stays stationary.
- **Scrollbar thumb compression:** While `|visual| > 0`, compress the scrollbar thumb height proportionally:
  `compressed_len = (thumb_len * viewport / (viewport + visual.abs() * 2.5)).max(MIN_THUMB * 0.5)`
  and pin the thumb flush against the stretched edge (top or bottom).
- **`always_bounce(bool)`:** Expose `.always_bounce(bool)` on `Scroller`—default `true` for main content pages and sidebars (so even short pages have tactile give), and `false` for compact dropdown menus and popovers.
- **Reduced motion:** When `cx.reduce_motion()` is `true`, bypass `Elastic` completely and return `Point::ZERO`.

---

## 6. Reusable Component Blueprints

Build these core primitives in `crates/ui` with consistent builder APIs:

| Component | Variants & Key Builders | Visual & Behavioral Details |
|---|---|---|
| **`Button`** | `.ghost()` (default), `.secondary()`, `.outline()`, `.primary()`, `.destructive()`; `.small()`, `.large()`; `.icon()`, `.label()`, `.detail()`, `.trailing()`, `.selected()`, `.disabled()`, `.frosted()`, `.tooltip()`, `.indicator()`, `.status(color)` | Regular inset `12px`, gap `6px`, icon `16px`. Uses `Glow` hover + `Pressing` (`0.96`). Supports `.reserve(labels)` to prevent width jitter when labels toggle, and smooth icon swaps (`SWAP_IN`/`SWAP_OUT` or `.blending()`). |
| **`Card`** | Row mode (default) or `.tile(width)`; `.cover()`, `.circle()`, `.eyebrow()`, `.meta()`, `.trailing()`, `.action()`, `.collapsed_action()`, `.chosen()`, `.lit(bool, color)`, `.tucked()`, `.loading()` | Unified list-item and grid-tile primitive. Uses `CARD_GROUP` for hover-revealed actions, `ClippedText` for auto-tooltips on truncated titles, `table_hover` `Glow`, and `PRESS_SCALE_CARD` (`0.975`). `Card::skeleton(id)` renders matching loading placeholders. |
| **`OptionCard`** | `.thumb(el)`, `.label()`, `.detail()`, `.selected()`, `.disabled()`, `.dashed()`, `.variant_menu()`, `.on_delete()` | Visual radio picker card for settings/themes/modes. Selected state renders a `2px` `foreground` ring offset outward by `2px` (`theme.radius + 4px`). Smooth `140ms` `HoverFade` on border and fill. |
| **`Switch`** | `.name()`, `.disabled()`, `.on_click()` | Pill track (`height = control_small * 0.85`, `width = height * 1.75`). Animates thumb `ml`, track bg, border, and knob color over `Motion::Control` (`110ms`). |
| **`Checkbox`** | `.label()`, `.name()`, `.disabled()`, `.silent()`, `.on_click()` | Square box (`control_small * 0.66`, radius capped at `side / 3`), `1px` border, SVG checkmark crossfading over `Motion::Control`. |
| **`TabBar`** | `TabBar::segmented(id, options, chosen, pick)` or `.items(buttons)`, `.blurred()`, `.reveal(idx)` | Pill container (`secondary` bg, `1px` `border`, `p_1`) holding small ghost buttons with concentric `tucked()` radii. When `max_w` is set, scrolls horizontally via wheel with soft `32px` edge-fade gradients instead of a scrollbar. |
| **`Input` & `Form`** | `Input` (single-line/multi-line text field, height `metrics.field`); `Form::new(id).field(...).row([...]).on_submit().on_dismiss()` | `Form` manages `Tab` / `Shift-Tab` focus cycling across fields, `Enter` submission, and `Escape` dismissal within `FORM_CONTEXT`. |
| **`Modal`** | `.detail()`, `.child()`, `.action(Button)`, `.aside()`, `.close_button()`, `.focus(&handle)`, `.on_dismiss()`, `.on_submit()` | Centered dialog (`radius * 2`, `popover` bg, `1px` `border`, `inset` padding) over `overlay` scrim. Uses `Rising` entrance + `Linger` exit, `EscapeGuard` (topmost modal wins), and `ModalFocus` to save/restore prior focus. |
| **`Popover` & `Menu`** | `Popover::new(key, group).button(btn).menu(Menu)` | Coordinated via lightweight `Popovers` group (only one open at a time). Supports click-to-toggle AND long-press-drag-to-pick. `Menu` renders `.popover_surface(cx)` with `Rising`/`Linger`, keyboard navigation, search filter, and hover-safe submenus (`160ms` close delay). |
| **`Toast`** | `.strong()`, `.detail()`, `.icon()`, `.tint()`, `.loading()`, `.progress(0..1)`, `.action()`, `.cancel()`, `.on_dismiss()` | Sonner-style stackable notification card (`popover` bg, `1px` `border`, `modal::corners`). Message sits slightly lifted from muted (`mix(muted_foreground, foreground, 0.2)`) while `.strong()` highlights the key subject in full `foreground`. |
| **`Tooltip` & `ClippedText`** | `.tip(key, Perch::Below \| Above \| Trailing \| Follow)`, `ClippedText::new(id, text)` | Perched tooltips wait `800ms` (prevents flicker on transit); `Follow` tooltips appear immediately. `ClippedText` automatically attaches a tooltip **only** when text actually overflows its box, with zero overhead when it fits. |
| **`Panel`** | `Panel::new(id, Side::Left \| Right, width).limits(min, max).on_resize()` | Resizable sidebar with `1px` edge border and deferred `12px` drag grip (`cursor_col_resize`) that automatically clears neighbour scrollbars. Pair with a `Sprung` `Slide` in the workspace shell for smooth open/close animation. |
| **`Badge` & `Kbd`** | `Badge::text()` / `Badge::icon()`; `Kbd::new("secondary-k").large()` | `Badge`: `1rem` pill on `muted` bg with `Text::Tiny` `SEMIBOLD` `muted_foreground`. `Kbd`: tactile keycap with `2px` bottom depth edge (`background.blend(border)`) and platform-aware modifier glyphs (`⌘⌃⌥⇧` on macOS, `Ctrl`/`Alt`/`Shift` elsewhere). |
| **`Scrollbar` & `Scroller`** | `Scroller::new(id, &bar).always_bounce(true)`, `Scrollbar::inset()` | Overlay scrollbar that stays unobtrusive until hovered/scrolled, with wheel-glide smoothing (`Glide`), middle-click autoscroll, and built-in Apple-style elastic overscroll (`Elastic`) via `.layer_translate(...)` plus thumb compression at boundaries. |

---

## 7. Accessibility & Polish Checklist

Before considering any screen or component complete, verify:
- [ ] **Zero hardcoded styling:** Every color, radius, font size, and control height reads from `cx.theme()` / `theme.metrics`.
- [ ] **Interactive feedback:** Every clickable button/card has `Glow` hover + `Pressing` tactile scale (or `HoverFade` for selection cards) and `cursor_pointer()`.
- [ ] **Truncation safety:** Every variable-length label uses `.min_w_0().truncate()` wrapped in `ClippedText` so nothing clips silently or blows out flex layouts.
- [ ] **Overlay hygiene:** Every modal/popover restores focus on close (`ModalFocus`), dismisses on `Escape` and outside click, and animates in/out (`Rising` + `Linger`).
- [ ] **Accessibility:** Every interactive element has a stable `.id()`, semantic `.role()`, and `aria_label` (icon-only buttons inherit their tooltip label). Lists use stable item IDs, never bare indices.
- [ ] **Reduced motion:** All springs, fades, and pulses short-circuit cleanly when `reduce_motion` is active.

---

## 8. How to Prompt Your Coding Agent With This Doc

Paste this short instruction above your app idea when starting a new session:

> **System / Design Instructions:**
> Build this GPUI application following the attached **GPUI Design System Specification (Sonora Design Language)**.
> 1. Pin `gpui` and `gpui_platform` to `https://github.com/sonorahq/gpui` in `[workspace.dependencies]`.
> 2. First scaffold `crates/ui` implementing `Theme` (dark + light tokens, `ActiveTheme`, `Themed`), `Metrics`, `Text`, `Rounding`/`tucked`, `Room`, `Glass`, `motion` (`Springs`, `Sprung`, `Glow`, `Pressing`, `Rising`, `Linger`), and `Scroller`/`Scrollbar` with built-in Apple-style elastic overscroll (`Elastic`, Section 5.5), plus only the reusable components from Section 6 that this app needs.
> 3. Follow the exact GPUI element conventions in Section 2.2 (`#[derive(IntoElement)]`, `base: Stateful<Div>`, `mem::take` + `refine(&overrides)`, `window.use_keyed_state` for ephemeral motion state).
> 4. Design the layout specifically for my app idea below—do **not** copy a music player layout—but apply this exact monochrome-first aesthetic, translucent hover/selection layering, concentric radii, `Inter` typography, spring-driven micro-interactions, and elastic overscroll on every scrollable view throughout `crates/views`.
>
> **My App Idea:**
> *(Describe your app, screens, and workflows here.)*

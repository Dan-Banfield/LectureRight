# LectureRight — Design Specification

**Date:** 2026-12-16
**Status:** Draft (pending user approval)
**Design Language:** [Sonora GPUI Design System](../../../sonora_gpui_design_system.md)

---

## 1. Intent & Why

University lecture recordings on Panopto ReCap (Newcastle University's `recap.cloud.panopto.eu`, configurable for any Panopto instance) are typically 50–120 minutes long and padded with spoken filler, admin announcements, anecdotes, and repetition. Students who want reliable revision material need notes that are **bite-sized and scannable to read** while remaining **complete on every examinable concept, formula, edge case, and worked example**.

LectureRight is a native Rust desktop application built on `sonorahq/gpui` following the Sonora Design System. It turns the end-to-end workflow—signing into Panopto ReCap, picking a lecture, pulling its transcript, distilling it locally via Antigravity (`agy`) on Hydrogen High, filing it into the right module folder, and reading it in a custom rich study-note renderer—into a fast, calm, local-first desktop experience.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Sonora-native GPUI UI:** Strictly implement the monochrome-first aesthetic, translucent interactive layers, concentric geometry (`tucked()`), `Inter` typography, proportional `Metrics`, responsive `Room` ladder, frosted glass tiers, spring micro-interactions (`Pressing`, `Glow`, `Rising`, `Linger`), and Apple-style `Elastic` overscroll across all scrollable views.
- **One-click ReCap SSO Sign-In:** Sign into Newcastle University ReCap (`recap.cloud.panopto.eu`, host configurable) via a native WebKitGTK login helper window that supports university SSO + MFA and captures `.ASPXAUTH` session cookies automatically, with manual cookie import and local transcript import as fallbacks.
- **Browse & Generate:** List and filter ReCap folders/modules and lecture sessions, show which lectures already have generated notes, and generate notes on demand with live progress feedback and cancellation.
- **High-signal Hydrogen High Distillation:** Invoke the locally installed `agy` CLI with `--model gemini-4-hydrogen-high` and `--json-schema` to strip lecture waffle/anecdotes while preserving 100% of substantive concepts, proofs, formulas, code, and exam-relevant details.
- **Automatic Module Organisation:** Sort generated notes into a clean module folder hierarchy in the sidebar (auto-extracted from Panopto folder/module metadata, e.g. `CSC2031`, with manual move/rename support) so every lecture is immediately findable.
- **Custom Pure-GPUI Rich Study Note Reader:** Render structured study notes natively in GPUI with:
  - Hero header (title, module badge, lecture date/duration, TL;DR summary, key takeaways)
  - Hierarchical headings (`H1`–`H3`) linked to a live sticky Table of Contents
  - Rich inline prose (bold, italic, inline code, inline math, highlighted key terms)
  - Semantic callouts (`Info`, `YouShouldKnow`, `ExamTip`, `Warning`, `Definition`, `Example`)
  - Syntax-highlighted code blocks with language badge and copy button
  - Native GPUI math typesetting (LaTeX-subset parser for fractions, super/subscripts, roots, sums/integrals/limits, matrices, Greek/math symbols, plus click-to-copy raw LaTeX)
  - Native GPUI diagrams & flowcharts (layered graph auto-layout painted with GPUI paths/canvas, typed node shapes, labelled directed edges, theme-reactive styling)
  - Structured tables, numbered step/process timelines, key-term glossaries, and collapsible self-check Q&A cards
  - Raw transcript drawer/modal, Markdown export, and one-click regeneration
- **GitHub & Commit Discipline:** Initialise a GitHub repository under the user's account and commit after every feature using Conventional Commits (`feat:`, `chore:`, `fix:`, `docs:`, `test:`).

### Non-Goals
- Video or audio playback/downloading from Panopto (transcript-only workflow).
- Cloud sync, multi-user accounts, or hosted backend services (strictly local-first).
- Full WYSIWYG rich-text note editor (notes are generated & read-first; users can rename, re-file into modules, export, delete, or regenerate).
- 100% coverage of arbitrary TeX/TikZ packages beyond standard university STEM LaTeX notation.

### Anti-Goals
- **Shallow summaries:** Dropping definitions, mathematical derivations, complexity bounds, or caveats to make notes artificially short. "Bite-sized" means well-chunked and structured, never incomplete.
- **Web-wrapper seams:** Embedding a webview inside the GPUI reading pane or breaking Sonora's dark/light crossfade, glass materials, or elastic scroll physics.
- **Event-loop conflicts:** Running GTK3/WebKitGTK in the same process as GPUI's Wayland/Vulkan loop.
- **Hardcoded styling:** Hardcoding hex colors, radii, or font sizes in `crates/views` instead of reading `cx.theme()` and `theme.metrics`.

---

## 3. Constraints & Environment

- **Platform:** Linux (Wayland/X11 + Vulkan). Verified installed: `rustc 1.100.0`, `webkit2gtk-4.1`, `gtk+-3.0`, `vulkan`, `wayland-client`, `xkbcommon`, `fontconfig`, `freetype2`, `gh`, `git`, `agy 1.5.30`.
- **GPUI Fork:** Pin `gpui` and `gpui_platform` to the same git `rev` of `https://github.com/sonorahq/gpui` in `[workspace.dependencies]`.
- **AI Backend:** Local `agy` CLI using the verified Hydrogen High model ID `gemini-4-hydrogen-high`. Invoked non-interactively via `--print --model gemini-4-hydrogen-high --disable-slash-commands --output-format json --json-schema <path>` (piping the prompt over stdin to avoid OS argv length limits on long transcripts). No API key management required—`agy` uses the user's existing local Antigravity login.
- **Panopto Auth:** Newcastle University ReCap (`recap.cloud.panopto.eu`) uses university SSO/MFA and authenticates Panopto web/data endpoints via the `.ASPXAUTH` cookie (plus auxiliary Panopto host cookies). Students do not have admin access to create OAuth2 API clients.
- **Fonts:** Embed `Inter` (Regular, Medium, SemiBold, Bold, Italic) in `assets/fonts/` per Sonora spec; use system `JetBrainsMono` (or fallback monospace) for code blocks and `Noto Sans Math` (verified installed) for mathematical glyphs.
- **Credential Hygiene:** Persist captured cookies only in `$XDG_DATA_HOME/lectureright/session.json` with `0600` POSIX permissions; never log cookie values or commit them to git.

---

## 4. Approaches Considered

| Approach | Summary | Trade-offs |
|---|---|---|
| **A. Structured JSON Note AST + Pure-GPUI Native Renderer *(Selected)*** | `agy` outputs a schema-enforced `.lrnote.json` AST; GPUI renders prose, callouts, syntax-highlighted code, native LaTeX-subset math layout, and native layered flowcharts/diagrams directly. WebKitGTK is isolated in a tiny `lectureright-auth` helper binary solely for SSO login. | 100% cohesive Sonora visual language, 120fps native elastic scrolling, instant light/dark theme crossfades across every diagram/equation, fast builds, zero webview compositing seams. Math covers standard STEM LaTeX rather than obscure TeX packages. |
| **B. Markdown + Embedded WebKitGTK Reader (KaTeX/Mermaid)** | `agy` outputs extended Markdown; WebKitGTK renders the reading pane with KaTeX and Mermaid.js. | Broad LaTeX/Mermaid syntax out of the box, but cannot composite cleanly into a Wayland GPUI Vulkan surface with Sonora's frosted glass, elastic overscroll, or animated theme crossfades. |
| **C. Native GPUI Reader + Embedded Typst/SVG Rasterizer** | Native GPUI renders text/callouts/code while embedded `typst` compiles equations/diagrams to SVG images. | High math typesetting fidelity, but adds heavy compile-time dependencies, large font assets, and breaks crisp live theme crossfading and inline selection inside rendered blocks. |

**Decision:** The user selected **Approach A** (and embedded WebKitGTK SSO login via isolated helper binary).

**Native GPUI Reader Scope (Approach A):**
- **Copy & Selection:** Per-block and whole-note copy actions (**Copy Markdown**, **Copy Section**, **Copy Code**, **Copy LaTeX**) rather than cross-block mouse-drag text selection in v1.
- **Inline vs. Display Math & Code:** Inline `Code` renders as tinted monospace `StyledText` runs and inline `Math` renders as rich Unicode mathematical `StyledText` runs (Greek letters, operators, Unicode super/subscripts, clean linear notation) inside native GPUI word-wrapped `StyledText`. Full 2D box-model mathematical typesetting (stacked fractions, radical bars, matrices, stacked sum/integral limits) is rendered by `MathBlock`.

---

## 5. System Architecture & Crate Boundaries

Following Section 2.1 of the Sonora Design System, UI primitives remain completely decoupled from business logic and views:

```text
LectureRight/
├── Cargo.toml                  # Workspace root, pins sonorahq/gpui rev
├── assets/
│   └── fonts/                  # Embedded Inter font family
├── docs/superpowers/specs/     # Design specifications
└── crates/
    ├── ui/                     # Domain-agnostic Sonora GPUI design system (depends ONLY on gpui)
    ├── core/                   # Pure-Rust domain models, Note AST, math parser, diagram layout,
    │                           # Panopto client, agy generator, local XDG storage (no GPUI dep)
    ├── state/                  # GPUI Entity models & async tokio orchestration
    ├── views/                  # App shell, title bar, sidebar, ReCap browser, Note Reader, modals
    ├── auth-helper/            # Standalone `lectureright-auth` GTK3/WebKitGTK SSO login window
    └── app/                    # Main `lectureright` GPUI binary entry point
```

### 5.1 `crates/ui` (Sonora Design System)
Implements the Sonora foundation plus **only** the Section 6 components LectureRight's screens actually use (per `sonora_gpui_design_system.md` §8), with zero domain knowledge:
- **Foundation:** `Theme::dark()`, `Theme::light()`, `Theme::fade` (320ms RGBA crossfade), `ActiveTheme`, `Glass` trait (`.glass(cx)`, `.popover_surface(cx)`, `.bar_surface(cx)` gated by blur setting), `Text` scale (`Tiny` through `Display`), `tabular()` OpenType `tnum`, `Rounding` presets + `tucked()` concentric radius calculator, `Metrics` scaled from base font size (`14px` default), and `Room` responsive breakpoint ladder + `Steady` jitter guard.
- **Motion & Elastic Scroll:** `Springs` (`PRESS`, `RELEASE`, `RESIZE`, `UNFOLD`, `OVERSCROLL`, `RESPONSIVE`, `SETTLE`), `Sprung`, `Motion` durations/easings, `Glow` (instant-on / 100ms fade-out), `Pressing` (reach-normalized press scale), `Rising` + `Linger` veil entrance/exit, `HoverFade`, `Skeleton` synced pulse, and `Scroller` / `Scrollbar` with Apple-style `Elastic` overscroll (asymptotic rubber-band `C = 0.55`, trackpad/momentum/wheel state machine, compositor `.layer_translate()`, thumb compression, `always_bounce`, and `reduce_motion` bypass).
- **Reusable Primitives Used by LectureRight:** `Button`, `Card`, `OptionCard` (for Settings theme/rounding cards), `Switch`, `TabBar`, `Input` (single-line search/field + multi-line paste area for fallback cookie/transcript import), `Modal`, `Popover` / flat action `Menu`, `Toast`, `Tooltip` / `ClippedText`, `Panel`, `Badge`, `Kbd`, `Skeleton`. Every interactive primitive follows Section 2.2 (`#[derive(IntoElement)]`, `base: Stateful<Div>`, `mem::take` + `refine(&overrides)`, `window.use_keyed_state`, semantic `.role()` and `aria_label`). Unused Sonora extras (`Checkbox`, multi-field `Form`, `Themed`, `Theme::tinted`, nested hover-safe submenus, middle-click autoscroll) are intentionally omitted to keep scope lean.

### 5.2 `crates/auth-helper` (`lectureright-auth`)
A tiny companion binary invoked by the main app when the user clicks **Sign in to ReCap**:
- Accepts `--host recap.cloud.panopto.eu` (default) and optional `--timeout 300`.
- Opens a clean GTK3 + `webkit2gtk-4.1` window titled *"Sign in to Panopto ReCap"* at `https://<host>/Panopto/Pages/Home.aspx`.
- Uses an ephemeral/app-scoped WebKit `WebsiteDataManager` cookie store and polls/observes the `CookieManager` on page loads and timer ticks (500ms) for a valid `.ASPXAUTH` cookie on `<host>` once the URL has returned to `https://<host>/Panopto/...` (i.e. post-SSO/MFA redirect).
- Once captured, extracts all cookies for `<host>` (e.g. `.ASPXAUTH`, `csrfToken`, `sandboxCookie`), prints a single JSON object `{ "host": "...", "cookies": [...], "cookie_header": "..." }` to stdout, closes the window, and exits `0`.
- If the user closes the window before completing login, exits with a non-zero code (`2` = cancelled) and no partial credentials written.

### 5.3 `crates/core`
Pure-Rust domain crate with comprehensive unit tests:

#### A. Panopto ReCap Client (`core::panopto`)
- Authenticates HTTP requests strictly against Panopto's **web session endpoints** using the captured cookie header (`.ASPXAUTH`, `csrfToken`, etc.) and `X-CSRF-Token` header when present—never assuming `/Panopto/Api/v1/*` OAuth2 Bearer endpoints accept browser cookies.
- **Session validation:** Probes `POST /Panopto/Services/Data.svc/GetSessions` with a lightweight `maxResults: 1` query (with redirects disabled or inspected so any redirect to SSO/login cleanly maps to `SessionExpired`).
- **Listing modules & lectures (student/VLE-compatible):**
  - Queries `POST /Panopto/Services/Data.svc/GetSessions` with `folderID: null` (Panopto's *"Everything"* / accessible sessions view, which returns Canvas/VLE-shared course recordings even when a student lacks folder-management permissions), supplemented by `POST /Panopto/Services/Data.svc/GetFoldersWithPermissions` and `GetFoldersList` where permitted, and derives the module folder list from both returned folders and session `FolderID`/`FolderName` fields so student accounts always see all their enrolled modules.
  - Supports pagination, search query, sort column/direction, and per-module filtering.
  - Normalises module names via a parser that extracts university module codes (e.g. `CSC2031`, `MAS1605`, `EEE2004`) and human titles so Panopto folder strings like `"2025-26 CSC2031 - Security and Programming Paradigms"` cleanly group under a module folder (`CSC2031 — Security and Programming Paradigms`).
- **Transcript retrieval:**
  1. Primary: `GET https://<host>/Panopto/Pages/Transcription/GenerateSRT.ashx?id=<session_id>&language=0` (with fallback probing without `language` param / alternate language codes if empty).
  2. Fallback: `POST https://<host>/Panopto/Pages/Viewer/DeliveryInfo.aspx` (`deliveryId=<session_id>&responseType=json&getCaptions=true`) to inspect `Delivery.AvailableCaptions` or inline caption segments.
  3. Parses SRT, WebVTT, or Panopto JSON caption arrays into a clean `Transcript { raw, segments: Vec<TranscriptSegment>, plain_text }` while deduplicating repeated ASR lines and stripping HTML/cue tags.
  4. Surfaces explicit typed errors (`SessionExpired`, `NoTranscriptAvailable`, `NetworkError`, `ParseError`) plus a cookie-redacted diagnostic summary ("Copy ReCap Diagnostic Info" in Settings/error banner) so any Newcastle tenant quirk is immediately diagnosable.

#### B. Study Note AST & Custom Render Engine Support (`core::note`)
Every generated study note is stored as a strongly typed, versioned JSON document (`schema_version: 1`, `.lrnote.json`):

```rust
pub struct StudyNote {
    pub schema_version: u32,
    pub id: String,
    pub title: String,
    pub module_code: Option<String>,
    pub module_name: String,
    pub lecture_date: Option<String>,
    pub duration_minutes: Option<u32>,
    pub source: NoteSource,              // Panopto { host, session_id, folder_id } | LocalImport { filename }
    pub generated_at: String,
    pub model: String,                   // "gemini-4-hydrogen-high"
    pub tldr: String,                    // 2-4 sentence executive synthesis
    pub key_takeaways: Vec<String>,      // Concise exam-critical takeaways
    pub sections: Vec<NoteSection>,      // Ordered top-level study sections
    pub glossary: Vec<GlossaryTerm>,     // Essential definitions & symbols
    pub self_check: Vec<CheckQuestion>,  // Active-recall Q&A with answers
}
```

Each `NoteSection` has an `id` (anchor for TOC scrolling), `heading`, optional `summary`, and `blocks: Vec<NoteBlock>`:
- `Heading { level: 2 | 3, id, text }`
- `Paragraph { spans: Vec<InlineSpan> }` — `InlineSpan` supports `Text`, `Bold`, `Italic`, `Code`, `Math(String)`, `Highlight`
- `BulletList { ordered: bool, items: Vec<ListItem> }` (supports nested sub-items)
- `Callout { kind: CalloutKind, title: String, body: Vec<InlineSpan>, bullets: Vec<Vec<InlineSpan>> }`
  - `CalloutKind`: `Info`, `YouShouldKnow`, `ExamTip`, `Warning`, `Definition`, `Example`
- `CodeBlock { language: String, caption: Option<String>, code: String }`
- `MathBlock { latex: String, label: Option<String>, explanation: Option<String> }`
- `Diagram { title: Option<String>, caption: Option<String>, kind: DiagramKind, direction: FlowDirection, nodes: Vec<DiagramNode>, edges: Vec<DiagramEdge> }`
  - `DiagramKind`: `Flowchart`, `Architecture`, `ConceptMap`, `StateMachine`
  - `FlowDirection`: `TopDown`, `LeftRight`
  - `DiagramNode`: `{ id, label, sublabel, shape: Process | Decision | StartEnd | Data | Highlight }`
  - `DiagramEdge`: `{ from, to, label, style: Solid | Dashed }`
- `Table { caption: Option<String>, headers: Vec<String>, rows: Vec<Vec<String>> }`
- `Timeline { title: Option<String>, steps: Vec<TimelineStep> }` — numbered step-by-step derivations, algorithms, or historical/process flows

Supporting pure-Rust engines inside `crates/core`:
- **LaTeX-subset Math Parser (`core::note::math`):** Parses inline and display LaTeX into a `MathNode` layout tree: `Frac(num, den)`, `SupSub { base, sup, sub }`, `Sqrt { index, body }`, `BigOp { symbol, lower, upper }` (`\sum`, `\prod`, `\int`, `\lim`), `Matrix { delim, rows }`, `Delim { left, right, body }`, `Text`, `Operator`, `Symbol` (comprehensive Greek + mathematical Unicode lookup table: `\alpha`–`\Omega`, `\leq`, `\geq`, `\neq`, `\approx`, `\in`, `\notin`, `\subset`, `\cup`, `\cap`, `\forall`, `\exists`, `\rightarrow`, `\Rightarrow`, `\leftrightarrow`, `\times`, `\cdot`, `\pm`, `\infty`, `\partial`, `\nabla`, `\mathbb{R,N,Z,Q,C}`, `\mathcal{O}`, etc.), with graceful fallback to readable raw text for any unknown macro.
- **Layered Diagram & Flowchart Layout (`core::note::diagram`):** Pure-Rust Sugiyama-style layered DAG layout (handles cycles gracefully via back-edge reversal): assigns topological ranks/layers, reduces crossings via barycenter ordering, computes deterministic node bounding boxes and routed orthogonal/bezier edge polylines + arrowhead geometry + edge label anchor points. Outputs normalized coordinates ready for direct GPUI `canvas` / `PathBuilder` painting.
- **Markdown Exporter (`core::note::export`):** Cleanly converts any `StudyNote` into portable Markdown (with `$...$` / `$$...$$`, Mermaid fenced blocks, and callout blockquotes) for clipboard copy or file export.

#### C. Local Antigravity (`agy`) Generator (`core::generator`)
- Spawns `agy` asynchronously:
  ```text
  agy --print \
      --model gemini-4-hydrogen-high \
      --disable-slash-commands \
      --output-format json \
      --json-schema <schema_file_path>
  ```
- Writes the prompt + cleaned lecture transcript to `agy`'s stdin (using a system prompt tuned specifically to remove spoken waffle, filler, anecdotes, and admin logistics while capturing 100% of examinable knowledge, deriving clean LaTeX for every equation, creating structured flowcharts/diagrams whenever processes/architectures/relationships appear, tagging exam-critical facts in `YouShouldKnow` / `ExamTip` callouts, and adding `Definition`, `CodeBlock`, `Table`, and `SelfCheck` blocks where genuinely helpful).
- Unwraps `agy`'s `--output-format json` envelope (handling both direct JSON payload and wrapped `result`/`text` fields, stripping accidental markdown fences if present), validates against `StudyNote`, assigns local IDs/timestamps, and supports clean process kill on user cancellation.
- Handles very long transcripts (>100k chars) safely via chunked-or-full strategy (modern Hydrogen High has a large context window, so full single-pass generation is the primary path; transcripts over a configurable safety threshold are cleanly compacted by merging adjacent segments first).

#### D. Local Storage (`core::storage`)
All data lives in `$XDG_DATA_HOME/lectureright/` (fallback `~/.local/share/lectureright/`):
- `settings.json` — theme mode (`Dark`/`Light`), font size (`14px` default), rounding preset, blur enabled, reduce motion, Panopto host (`recap.cloud.panopto.eu`), `agy` binary path (`agy`), model ID (`gemini-4-hydrogen-high`).
- `session.json` (`0600`) — saved Panopto host, captured cookie header, timestamp.
- `library.json` — lightweight index of modules (custom folders + auto-created Panopto modules) and note metadata for instant startup & search.
- `notes/<module_slug>/<note_id>.lrnote.json` — full `StudyNote` documents.
- `transcripts/<note_id>.txt` — cached raw cleaned transcripts for inspection or regeneration without re-fetching from Panopto.

---

## 6. UI Layout & User Flows (`crates/views`)

### Window Shell & Quick Switcher (`Ctrl+K`)
- Custom Sonora title bar (`metrics.title_bar` height, `title_bar_border` hairline): sidebar toggle, app title / current breadcrumb, centered quick search trigger (`Ctrl+K` `Kbd`), ReCap connection status pill (green dot when signed in, click to connect/manage), Light/Dark theme crossfade toggle, Settings icon button.
- **Global Quick Switcher (`Ctrl+K`):** Opens a centered Sonora `Modal` that instantaneously fuzzy-filters across:
  1. Saved module folders and lecture notes (title, module code/name, section headings, and glossary terms indexed in `library.json`), jumping straight to the note (and scrolling to the matching section if a heading matched).
  2. Currently loaded ReCap lectures (from the in-memory session cache, so no surprise network spam while typing).
  3. Quick commands (*Switch Light/Dark Theme*, *Sign in / Reconnect ReCap*, *Import Local Transcript*, *Open Settings*).
- **Settings Modal:** Theme picker (`OptionCard` for Dark / Light with animated 320ms crossfade), base font size (`12px`–`18px`), corner rounding preset (`Square`, `Subtle`, `Rounded`, `Round`), frosted glass blur `Switch`, reduce motion `Switch`, Panopto host `Input`, `agy` binary path & model `Input` (default `gemini-4-hydrogen-high`), and ReCap session status / sign-out / diagnostic copy button.
- Resizable left `Panel` sidebar (`sidebar` recessed surface, `sidebar_border` divider, `220px–360px` drag grip) containing two clean sections:
  1. **Panopto ReCap:** *"All Lectures"* (live ReCap browser) + quick action *"Import Transcript"*.
  2. **My Modules (Folder View):** Collapsible module folders sorted alphabetically by module code/name, each showing a `Badge` with its note count and nested lecture note items with smooth `Glow` hover and `sidebar_accent` active highlight. Right-click / context `Popover` on modules and notes lets the user rename a module, move a note to another module, export Markdown, or delete.
- Main content area adapts via `Room::of(width)` and renders one of two primary workspaces:

### Workspace 1: Panopto ReCap Lecture Browser
- **Unauthenticated state:** Calm centered card explaining Newcastle ReCap sign-in with primary **"Sign in with ReCap"** button (launches `lectureright-auth`), editable Panopto host field (defaults to `recap.cloud.panopto.eu`), secondary **"Paste Session Cookie"** modal option, and **"Import Local Transcript"** option so the app is useful even offline.
- **Authenticated state:**
  - Top bar with module filter `TabBar`, search `Input`, refresh button, and sort selector (Newest / Title).
  - Scrollable lecture list inside `Scroller` (`always_bounce(true)`) using Sonora `Card` rows: lecture title (`ClippedText`), module eyebrow, date & duration (`tabular()`), status indicator (*"Notes Ready"* badge or *"Generate Notes"* primary/secondary button).
  - Clicking **Generate Notes** enqueues the job, shows an animated progress `Toast` + inline loading state on the card (*"Downloading transcript…"* → *"Distilling with Hydrogen High…"* → *"Filed under CSC2031"*), and immediately lets the user jump into the generated note (or auto-opens it when complete).

### Workspace 2: Custom Rich Study Note Reader
- Sticky `.bar_surface(cx)` frosted header bar with module folder pill, lecture title, date/duration metadata, and compact action buttons: **Copy Markdown**, **View Transcript**, **Move Module**, **Regenerate**.
- Two-column responsive layout inside `Room`:
  - **Main Reading Column** (max-width `780px` centered inside `Scroller` with Apple-style elastic overscroll, generous vertical rhythm):
    - **Hero Header:** Module badge, `Text::Display`/`Title` lecture title, date/duration/model metadata, and a subtle bordered **TL;DR + Key Takeaways** summary card.
    - **Rich Blocks:**
      - `Heading`: Crisp typographic hierarchy with subtle hairline divider on `H2`.
      - `Paragraph` & `BulletList`: Inter body copy at comfortable reading leading rendered via native GPUI `StyledText`, with inline `Code` rendered as background-tinted monospace runs, inline `Highlight` tints, and inline `Math` rendered as styled Unicode mathematical runs (Greek, operators, Unicode super/subscripts).
      - `Callout`: Left `3px` semantic accent bar (`status_info`, `status_warning`, `status_success`, `status_error`, or monochrome `foreground` for `Definition`/`Example`), subtle translucent surface tint, crisp icon + uppercase micro-label (`INFO`, `YOU SHOULD KNOW`, `EXAM TIP`, `WARNING`, `DEFINITION`, `EXAMPLE`), bold title, and rich body.
      - `CodeBlock`: Recessed surface (`secondary` + `1px` `border` + concentric inner radius), header bar with language badge + caption + copy `Button`, syntax-highlighted monospace lines via `syntect` mapped cleanly to the active Sonora dark/light theme.
      - `MathBlock`: Centered formula card with subtle surface/border, custom GPUI 2D box-model layout rendering (true stacked fractions with hairline rule, raised/lowered scripts, radical bars, large $\sum$/$\int$ operators with stacked limits, bracketed matrices), optional equation label, concise plain-English explanation underneath, and hover copy-LaTeX button.
      - `Diagram`: Framed interactive-feeling canvas card (`secondary` surface, `1px` `border`), optional title/caption, GPUI `canvas` painting routed curves/polylines + crisp arrowheads + edge labels + Sonora-styled node cards (distinct silhouettes for Start/End pills, Decision diamonds, Process rounded boxes, Data parallelograms, Highlight accented nodes), automatically re-colored on Dark/Light theme crossfades.
      - `Table`: Sonora-styled header (`table_head`), hairline `table_row_border` rows, subtle `table_hover` on row hover, `tabular()` numeric cells.
      - `Timeline`: Connected vertical spine with numbered circular step badges and structured step cards.
      - **Glossary** & **Self-Check Q&A** at the bottom of the note: compact two-column definition grid and interactive click-to-reveal answer cards (animated height/opacity, respecting `reduce_motion`).
  - **Right Outline Rail** (shown at `Room::Vast+`, collapsible toggle on narrower windows): Sticky Table of Contents listing every section heading + Glossary/Self-Check, clicking smoothly scrolls to the section.

---

## 7. Git & GitHub Workflow

1. Initialise git in `/home/dbanfi/Documents/Projects/LectureRight` with a clean `.gitignore` (excluding `target/`, `.DS_Store`, `session.json`, local temp files).
2. Create and push the remote GitHub repository (`LectureRight`) to the user's authenticated `gh` account.
3. Commit incrementally after every logical feature/milestone using Conventional Commits (`chore: ...`, `feat: ...`, `fix: ...`, `test: ...`, `docs: ...`) and push cleanly.

---

## 8. Calls Made for Your Review & What's Left to the Builder

### Calls Made by Agent (Confirm or Override)
- **Default Panopto host:** Pre-filled to `recap.cloud.panopto.eu` (Newcastle University) and editable in Sign-In / Settings; uses Panopto's cookie-authenticated `Data.svc` + `GenerateSRT.ashx` / `DeliveryInfo.aspx` web endpoints (student/VLE compatible) rather than OAuth2 `/Api/v1/*`.
- **Reader copy & inline math:** Per-block and whole-note copy buttons (**Copy Markdown**, **Copy Section**, **Copy Code**, **Copy LaTeX**) rather than cross-block mouse-drag selection in v1; inline `Math`/`Code` inside wrapping paragraphs uses styled Unicode/monospace `StyledText` runs while full 2D mathematical box layout (stacked fractions, roots, matrices, limits) lives in `MathBlock`.
- **Lean Sonora `crates/ui`:** Implements the full Sonora theme, typography, metrics, glass, spring motion, and Apple-style elastic `Scroller`, plus only the Section 6 primitives LectureRight's screens use (skipping unused `Checkbox`, multi-field `Form`, `Theme::tinted`, and nested hover-safe submenus).
- **`Ctrl+K` Quick Switcher:** Fuzzy-searches saved modules, note titles, section headings, glossary terms, cached ReCap lectures, and app commands (lightweight metadata index in `library.json`, no heavy full-text body highlighter).
- **Storage format & location:** Human-readable `.lrnote.json` files under `$XDG_DATA_HOME/lectureright/` so notes are easy to back up or inspect, with `0600` permissions on `session.json`.
- **Fallback paths:** Included manual cookie paste + local `.srt`/`.vtt`/`.txt` transcript import alongside WebKitGTK SSO sign-in so the app remains usable offline or if Newcastle changes SSO flows.
- **Interactive study extras:** Added collapsible **Self-Check Q&A** and **Glossary** sections to the Note AST in addition to prose, headings, math, diagrams, flowcharts, code, tables, timelines, and semantic callouts.
- **GitHub repo visibility:** Will create `LectureRight` as a **private** repo by default unless you prefer public.

### Left to the Builder
- Exact `sonorahq/gpui` git commit SHA to pin (use the latest compatible commit on `main` at scaffold time and verify clean compilation).
- Exact `syntect` theme palette mapping to Sonora dark/light tokens.
- Exact SVG icon set (embedded minimal Lucide-style SVGs in `assets/icons/`).
- Fine-grained JSON schema constraints and retry/repair prompts for `agy` output validation.

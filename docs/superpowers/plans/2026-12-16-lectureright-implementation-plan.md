# LectureRight — Implementation Plan

**Design Spec:** [2026-12-16-lectureright-design.md](../specs/2026-12-16-lectureright-design.md)
**Design System:** [sonora_gpui_design_system.md](../../../sonora_gpui_design_system.md)
**Pinned `sonorahq/gpui` rev:** `469cee3ae1d5b6156f77a36ec01c3a60b94b6997`
**GitHub Target:** `Dan-Banfield/LectureRight` (private, `main` branch, Conventional Commits after every milestone)

---

## Milestone 1 — Git/GitHub Setup, Fonts & Cargo Workspace Scaffold
**Commit:** `chore: initialize Cargo workspace, assets, and GitHub repo`
1. Initialize git repository (`main`), create `.gitignore` (ignoring `target/`, `*.log`, `.DS_Store`, `session.json`).
2. Create private GitHub repository `Dan-Banfield/LectureRight` via `gh repo create` and connect `origin`.
3. Fetch official static `Inter` font files (`Regular`, `Medium`, `SemiBold`, `Bold`, `Italic`) into `assets/fonts/`.
4. Create workspace `Cargo.toml` pinning `gpui` and `gpui_platform` to `https://github.com/sonorahq/gpui` rev `469cee3ae1d5b6156f77a36ec01c3a60b94b6997`, with 6 crates: `crates/ui`, `crates/core`, `crates/state`, `crates/views`, `crates/auth-helper`, `crates/app`.
5. Create minimal crate manifests and lib/main stubs.
6. **Verify:** `cargo fetch` and `cargo check --workspace` succeed cleanly. Commit and push.

## Milestone 2 — Sonora GPUI Design System (`crates/ui`)
**Commit:** `feat: implement Sonora GPUI design system and elastic scroller`
1. Inspect `sonorahq/gpui` fork APIs directly from the fetched Cargo checkout to ensure exact method signatures (`backdrop_blur`, `layer_scale`, `layer_translate`, `blur`, `SpringConfig`, `SpringState`, `reduce_motion`, `ScrollEvent`, `accesskit::Role`, etc.).
2. Implement `crates/ui/src/`:
   - `theme.rs`: `Theme::dark()`, `Theme::light()`, `ThemeMode`, `Theme::fade` (320ms RGBA ease-out crossfade), `ActiveTheme`, `Glass` trait (`.glass`, `.popover_surface`, `.bar_surface`).
   - `metrics.rs`: `Text` scale (`Tiny`..`Display`), `tabular()`, `Rounding` presets + `tucked()` concentric radius helper, `Metrics`, `Room` ladder + `Steady`.
   - `motion.rs`: `Springs` (`PRESS`, `RELEASE`, `RESIZE`, `UNFOLD`, `OVERSCROLL`, `RESPONSIVE`, `SETTLE`), `Sprung`, `Motion` durations/easings, `Glow`, `Pressing`, `Rising` / `Linger`, `HoverFade`, `Skeleton` pulse, `reduce_motion` support.
   - `scroller.rs`: `Scroller` + `Scrollbar` with Apple-style `Elastic` overscroll (`rubber_band` / `unrubber_band`, `C = 0.55`, trackpad/momentum/wheel state machine, `.layer_translate()`, thumb compression, `always_bounce`).
   - `icons.rs`: Crisp minimal inline/embedded SVG icons for sidebar, callouts, actions, math/code/diagram headers, window chrome.
   - `components/`: `button.rs`, `card.rs`, `option_card.rs`, `switch.rs`, `tab_bar.rs`, `input.rs` (single-line & multi-line text input with keyboard editing, clipboard copy/paste, cursor & selection), `modal.rs`, `popover.rs`, `toast.rs`, `tooltip.rs` (`ClippedText`), `panel.rs`, `badge.rs`, `kbd.rs`, `skeleton.rs`.
3. **Verify:** `cargo test -p ui` (unit tests for rubber-band inverse math, `tucked()`, `Room`, theme interpolation) and `cargo check -p ui`. Commit and push.

## Milestone 3 — StudyNote AST, LaTeX Math Parser, Diagram Layout & Markdown Export (`crates/core::note`)
**Commit:** `feat: add StudyNote AST, LaTeX math parser, flowchart layout, and Markdown export`
1. `crates/core/src/note/ast.rs`: `StudyNote` schema v1, `NoteSection`, `NoteBlock` (`Heading`, `Paragraph`, `BulletList`, `Callout`, `CodeBlock`, `MathBlock`, `Diagram`, `Table`, `Timeline`), `InlineSpan` (`Text`, `Bold`, `Italic`, `Code`, `Math`, `Highlight`), `CalloutKind` (`Info`, `YouShouldKnow`, `ExamTip`, `Warning`, `Definition`, `Example`), `GlossaryTerm`, `CheckQuestion`, `NoteSource`, strict JSON Schema (`study_note_json_schema()`), and a rich built-in sample/demo lecture note.
2. `crates/core/src/note/math.rs`: Recursive-descent LaTeX-subset parser -> `MathNode` (`Frac`, `SupSub`, `Sqrt`, `BigOp`, `Matrix`, `Delim`, `Symbol`, `Operator`, `Text`, `Group`), Greek & math Unicode symbol table, and `render_inline_math()` for `StyledText`.
3. `crates/core/src/note/diagram.rs`: Pure-Rust layered DAG/flowchart layout engine (`TopDown` & `LeftRight`, cycle handling via back-edge detection, barycenter crossing reduction, deterministic node rects, routed edge polylines, arrowheads, label anchors).
4. `crates/core/src/note/export.rs`: Clean Markdown exporter (`to_markdown(&StudyNote)`).
5. **Verify:** `cargo test -p lectureright-core` covering AST serde, schema validity, math parsing/Unicode rendering, cyclic/acyclic diagram layout, and Markdown export. Commit and push.

## Milestone 4 — Panopto ReCap Client, `agy` Hydrogen High Generator & Local XDG Storage (`crates/core`)
**Commit:** `feat: implement Panopto ReCap client, agy Hydrogen High generator, and XDG storage`
1. `crates/core/src/panopto.rs`:
   - Cookie-backed HTTP client (`reqwest`, `redirect::Policy::none()` for session checks) with configurable host (default `recap.cloud.panopto.eu`) and `X-CSRF-Token` extraction from cookies.
   - `verify_session()`, `list_sessions_and_folders()` (querying `GetSessions` with `folderID: null` + `GetFoldersWithPermissions` + deriving module list from session metadata), module code/name normalizer (`CSC2031`, etc.).
   - `download_transcript()` trying `GenerateSRT.ashx?id=<id>&language=0` (and parameter fallbacks) then `DeliveryInfo.aspx` caption JSON fallback; SRT/VTT/JSON parser & ASR deduplicator.
   - Cookie-redacted diagnostic report generator for troubleshooting tenant quirks.
2. `crates/core/src/generator.rs`:
   - Async `agy` CLI runner invoking `agy --print --model gemini-4-hydrogen-high --disable-slash-commands --output-format json --json-schema <schema_file>`, piping system prompt + cleaned transcript over stdin.
   - Robust JSON unwrapper (handles `agy` JSON output envelope or fenced JSON) + 1 repair retry on schema mismatch + clean child kill on cancellation.
3. `crates/core/src/storage.rs`:
   - XDG data storage (`$XDG_DATA_HOME/lectureright/`): `settings.json`, `session.json` (`0600` mode), `library.json` (metadata + section headings + glossary index for `Ctrl+K`), `notes/<module_slug>/<id>.lrnote.json`, `transcripts/<id>.txt`.
   - Module folder CRUD, note save/load/move/rename/delete, demo note seeding on clean start.
4. **Verify:** `cargo test -p lectureright-core` (SRT/VTT parsing, module code extraction, `agy` envelope extraction, storage round-trip, `0600` permissions). Commit and push.

## Milestone 5 — Isolated WebKitGTK ReCap SSO Auth Helper (`crates/auth-helper`)
**Commit:** `feat: add isolated WebKitGTK ReCap SSO sign-in helper binary`
1. Implement `crates/auth-helper/src/main.rs` (`lectureright-auth`):
   - CLI flags `--host <host>` (default `recap.cloud.panopto.eu`), `--timeout <secs>`.
   - Opens GTK3 + `webkit2gtk-4.1` window at `https://<host>/Panopto/Pages/Home.aspx`.
   - Polls WebKit `CookieManager` on load completion & 500ms interval until `.ASPXAUTH` is set for `<host>` and URL is back on `<host>/Panopto/...`.
   - Prints `{ "host", "cookies", "cookie_header" }` JSON to stdout and exits `0`; exits `2` on window close.
2. **Verify:** `cargo build -p auth-helper` succeeds cleanly. Commit and push.

## Milestone 6 — GPUI State & Async Orchestration (`crates/state`)
**Commit:** `feat: add GPUI application state and async generation orchestration`
1. `crates/state/src/`:
   - `runtime.rs`: Shared Tokio runtime bridge to GPUI async tasks.
   - `app_state.rs`: Central `AppState` GPUI `Entity` holding `Settings`, `AuthState`, `RecapBrowserState`, `LibraryState`, `GenerationState`, `ToastStore`, active route (`RecapBrowser` | `NoteReader(note_id)`), active modal, and `QuickSwitcher` query/results.
   - Actions: `sign_in_recap()` (spawns `lectureright-auth`), `connect_with_cookie()`, `sign_out()`, `refresh_recap_lectures()`, `generate_notes_for_session()`, `generate_notes_from_local_transcript()`, `cancel_generation()`, `select_note()`, `move_note_to_module()`, `rename_module()`, `delete_note()`, `update_settings()`, `toggle_theme()` (triggers `Theme::fade`).
2. **Verify:** `cargo check -p state`. Commit and push.

## Milestone 7 — Custom Pure-GPUI Rich Study Note Reader (`crates/views::reader`)
**Commit:** `feat: build custom pure-GPUI rich study note reader`
1. `crates/views/src/reader/`:
   - `mod.rs`: Sticky `.bar_surface(cx)` reader header, responsive two-column `Room` layout (centered `780px` reading column in elastic `Scroller` + sticky right Outline TOC on `Room::Vast+`).
   - `blocks.rs`: Hero + TL;DR + Key Takeaways, Headings with anchors, `StyledText` Paragraphs & nested BulletLists (bold, italic, inline tinted monospace code, highlight, inline Unicode math), Semantic Callouts (`Info`, `YouShouldKnow`, `ExamTip`, `Warning`, `Definition`, `Example`), Tables, Timelines, Glossary grid, Collapsible Self-Check Q&A cards.
   - `code.rs`: `syntect`-powered syntax-highlighted code block mapped cleanly to Sonora dark/light tokens with language badge and Copy button.
   - `math.rs`: Native GPUI 2D box-model renderer for `MathNode` (stacked fractions with hairline divider, raised/lowered scripts, radical bars, large $\sum$/$\int$/$\prod$/$\lim$ with stacked limits, bracketed matrices) + Copy LaTeX button.
   - `diagram.rs`: GPUI `canvas` / `PathBuilder` renderer consuming `core::note::diagram::LayoutGraph` to draw routed edges, arrowheads, edge labels, and Sonora-styled node silhouettes (`StartEnd`, `Process`, `Decision`, `Data`, `Highlight`), reactive to Dark/Light theme crossfades.
2. **Verify:** `cargo check -p views`. Commit and push.

## Milestone 8 — App Shell, Sidebar, ReCap Browser, Modals & Entry Point (`crates/views`, `crates/app`)
**Commit:** `feat: wire Sonora app shell, ReCap browser, module sidebar, and modals`
1. `crates/views/src/`:
   - `title_bar.rs`: Custom Sonora title bar (sidebar toggle, breadcrumb, `Ctrl+K` pill, ReCap status pill, theme toggle, settings button).
   - `sidebar.rs`: Resizable left `Panel` with ReCap section (*All Lectures*, *Import Transcript*) and collapsible sorted **Module Folders** with note count `Badge`s and per-note/module actions.
   - `recap_browser.rs`: Unauthenticated ReCap onboarding card + authenticated lecture browser (`TabBar` module filter, search `Input`, refresh/sort, `Card` list with *Generate Notes* / live progress / *Open Notes*).
   - `modals.rs`: `SignIn / PasteCookie`, `ImportTranscript`, `QuickSwitcher` (`Ctrl+K`), `TranscriptViewer`, `MoveModule`, `Settings` (Dark/Light `OptionCard`s, font size, rounding, blur, reduce motion, Panopto host, `agy` model, diagnostic copy).
   - `shell.rs`: Root GPUI view composing title bar, animated sidebar `Panel`, active workspace, toast stack, and modal overlay layer.
2. `crates/app/src/main.rs`: Embeds `Inter` fonts, configures GPUI `Application` & keybindings, initializes `Theme` global & `AppState`, opens the main window.
3. **Verify:** `cargo test --workspace`, `cargo build --workspace`, and live smoke verification (`agy` schema check + launching `lectureright`). Final polish commit & push to `Dan-Banfield/LectureRight`.

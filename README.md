# LectureRight

A native Rust desktop application built on [`sonorahq/gpui`](https://github.com/sonorahq/gpui) following the **Sonora GPUI Design System** ([sonora_gpui_design_system.md](sonora_gpui_design_system.md)) that distils Panopto ReCap lectures (pre-configured for Newcastle University's `recap.cloud.panopto.eu`) into bite-sized, exam-complete study notes using your locally installed Antigravity CLI (`agy`) on **Gemini 4 Hydrogen (High)**.

## Features

- **Sonora Design System (`crates/ui`):** Monochrome-first dark & light themes with 320ms smooth RGBA crossfades, frosted glass tiers, concentric `tucked()` corner geometry, embedded `Inter` typography with OpenType tabular numerals, spring physics (`Pressing`, `Glow`, `Rising`), and Apple-style elastic overscroll (`Elastic`) on every scrollable view.
- **Native ReCap SSO Sign-In (`crates/auth-helper`):** Launches an isolated WebKitGTK window (`lectureright-auth`) for Newcastle University SSO/MFA, automatically captures `.ASPXAUTH` session cookies into `0600` local XDG storage, plus fallback cookie paste and local `.srt`/`.vtt`/`.txt` transcript import.
- **Hydrogen High Distillation (`crates/core`):** Downloads transcripts from Panopto ReCap, strips spoken waffle and anecdotes, and runs local `agy --print --model gemini-4-hydrogen-high --json-schema ...` to produce structured `.lrnote.json` study notes.
- **Automatic Module Folder Sorting:** Normalises university module codes (e.g. `CSC2031`, `CSC2032`) into collapsible sidebar module folders with rename, move, delete, and `Ctrl+K` Quick Switcher navigation across modules, notes, headings, glossary terms, and commands.
- **Custom Pure-GPUI Study Note Reader (`crates/views`):**
  - Hero header, TL;DR synthesis, and key takeaways
  - Hierarchical headings with sticky right-hand outline navigation
  - Rich inline prose (bold, italic, tinted monospace code, highlights, inline Unicode maths)
  - Semantic callouts (*Info*, *You Should Know*, *Exam Tip*, *Warning*, *Definition*, *Example*)
  - Syntax-highlighted code blocks (`syntect`) with one-click Copy
  - Native 2D mathematical box-model renderer (stacked fractions, super/subscripts, roots, $\sum$/$\int$ limits, matrices) with Copy LaTeX
  - Native GPUI `PathBuilder` flowchart & architecture diagram renderer (layered auto-layout, arrowheads, dashed/solid edges, diamond decisions)
  - Structured tables, numbered step timelines, glossary cards, and interactive click-to-reveal Self-Check recall Q&As
  - Full Markdown export and cached transcript viewer

## Building & Running

```bash
# Build both `lectureright` and the sibling `lectureright-auth` SSO helper
cargo build --workspace

# Run unit tests
cargo test --workspace

# Launch LectureRight
./target/debug/lectureright
```

## Keyboard Shortcuts

- `Ctrl+K` — Open Quick Switcher (modules, notes, headings, glossary, commands)
- `Ctrl+B` — Toggle Module Sidebar
- `Ctrl+,` — Open Settings
- `Esc` — Close active modal

## Workspace Layout

- `crates/ui` — Domain-agnostic Sonora GPUI design system
- `crates/core` — `StudyNote` AST, LaTeX math parser, layered diagram layout, Panopto client, `agy` runner, XDG storage
- `crates/state` — GPUI `Entity` state and Tokio async orchestration
- `crates/views` — Title bar, module sidebar, ReCap browser, custom note reader, modals
- `crates/auth-helper` — Isolated GTK3 + WebKitGTK SSO sign-in binary (`lectureright-auth`)
- `crates/app` — Main `lectureright` GPUI entry point

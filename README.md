# LectureRight

A native Rust desktop application built on [`sonorahq/gpui`](https://github.com/sonorahq/gpui) following the **Sonora GPUI Design System** ([sonora_gpui_design_system.md](sonora_gpui_design_system.md)) that distils Panopto ReCap lectures (pre-configured for Newcastle University's `recap.cloud.panopto.eu`) into bite-sized, exam-complete study notes using your locally installed Antigravity CLI (`agy`) on **Gemini 4 Hydrogen (High)**.

## Features

- **Lecture progress** — Select **Mark read** in ReCap or the note reader. Completed notes show a checkmark in the sidebar. Select **Completed** to mark a lecture unread again. Progress is saved locally.

- **Sonora Design System (`crates/ui`):** Monochrome-first dark & light themes with 320ms smooth RGBA crossfades, frosted glass tiers, concentric `tucked()` corner geometry, embedded `Inter` typography with OpenType tabular numerals, spring physics (`Pressing`, `Glow`, `Rising`), and Apple-style elastic overscroll (`Elastic`) on every scrollable view.
- **Native ReCap SSO Sign-In (`crates/auth-helper`):** Launches an isolated WebKitGTK window (`lectureright-auth`) for Newcastle University SSO/MFA, automatically captures `.ASPXAUTH` session cookies into `0600` local XDG storage, with a fallback option to paste a session cookie.
- **Hydrogen High Distillation (`crates/core`):** Transcribes ReCap audio locally with Whisper Small.en Q5, and runs local `agy --print --model gemini-4-hydrogen-high --json-schema ...` to produce structured `.lrnote.json` study notes.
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

## Local transcription

Generate Notes selects a ReCap audio stream when available, otherwise it extracts audio from a playback stream. FFmpeg writes temporary 16 kHz mono audio. Whisper uses Vulkan with a CPU retry, four threads, flash attention, Silero voice activity detection and a vocabulary prompt from the lecture title, module and saved glossary terms. The temporary audio is removed when transcription ends or is cancelled.

The first run downloads Small.en Q5_1 and Silero v6.2 from Hugging Face (about 183 MiB total). LectureRight verifies their SHA-256 checksums and caches them in `$XDG_CACHE_HOME/lectureright/models` (normally `~/.cache/lectureright/models`). Audio stays local. The transcript goes to Gemini via `agy` and is saved alongside the generated note.

For the faster Iris Xe backend, run `./scripts/install-whisper` once with a recent Git, CMake and the Vulkan build dependencies below. It builds pinned whisper.cpp sources and installs a private executable in `$XDG_DATA_HOME/lectureright/bin` (normally `~/.local/share/lectureright/bin`). The app prefers this build and falls back to its bundled Whisper worker if unavailable.

## Building & Running

Install FFmpeg and the Vulkan loader plus your GPU driver. Building the bundled whisper.cpp backend also needs CMake, a C++ compiler, libclang, Vulkan headers and `glslc`. On Arch Linux with Intel graphics these are provided by `ffmpeg vulkan-icd-loader vulkan-intel cmake gcc clang vulkan-headers shaderc`.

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

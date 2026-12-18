# LectureRight

A native Rust desktop application built on [`sonorahq/gpui`](https://github.com/sonorahq/gpui) following the **Sonora GPUI Design System** ([sonora_gpui_design_system.md](sonora_gpui_design_system.md)) that distils Panopto ReCap lectures (pre-configured for Newcastle University's `recap.cloud.panopto.eu`) into structured study notes using your choice of locally installed AI CLI agent and model.

## Features

- **Lecture progress** — Select **Mark read** in ReCap or the note reader. Completed notes show a checkmark in the sidebar. Select **Completed** to mark a lecture unread again. Progress is saved locally.

- **Sonora Design System (`crates/ui`):** Monochrome-first dark & light themes with 320ms smooth RGBA crossfades, frosted glass tiers, concentric `tucked()` corner geometry, embedded `Inter` typography with OpenType tabular numerals, spring physics (`Pressing`, `Glow`, `Rising`), and Apple-style elastic overscroll (`Elastic`) on every scrollable view.
- **Native ReCap SSO Sign-In (`crates/auth-helper`):** Launches an isolated WebKitGTK window (`lectureright-auth`) for Newcastle University SSO/MFA, automatically captures `.ASPXAUTH` session cookies into `0600` local XDG storage, with a fallback option to paste a session cookie.
- **CLI Agent Distillation (`crates/core`):** Transcribes ReCap audio locally with Whisper Small.en Q5, then uses the selected CLI and study note schema to produce structured `.lrnote.json` study notes.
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

The first run downloads Small.en Q5_1 and Silero v6.2 from Hugging Face (about 183 MiB total). LectureRight verifies their SHA-256 checksums and caches them in `$XDG_CACHE_HOME/lectureright/models` (normally `~/.cache/lectureright/models`). Audio stays local. The transcript goes to the provider configured in the selected CLI and is saved alongside the generated note.

For the faster Iris Xe backend, run `./scripts/install-whisper` once with a recent Git, CMake and the Vulkan build dependencies below. It builds pinned whisper.cpp sources and installs a private executable in `$XDG_DATA_HOME/lectureright/bin` (normally `~/.local/share/lectureright/bin`). The app prefers this build and falls back to its bundled Whisper worker if unavailable.

## Linux build and release checks

Use current stable Rust with the 2024 edition, Cargo, rustfmt, Clippy, Git, pkg-config, Make, CMake, a C++ compiler and libclang. The helper needs GTK 3, GLib, WebKitGTK 4.1 and libsoup 3. GPUI builds the X11 and Wayland backends. Install the X11/XCB, xkbcommon, Wayland, fontconfig, FreeType and graphics development libraries. Install FFmpeg, Vulkan headers, the Vulkan loader, a working driver for your GPU and glslc for Whisper. The tests use Python 3 for a fake CLI. The separate schema check needs Python's jsonschema package.

On Arch Linux with Intel graphics, install the following packages alongside the Rust toolchain. Substitute the appropriate Vulkan driver on other GPUs.

```bash
sudo pacman -S --needed base-devel git cmake clang pkgconf gtk3 webkit2gtk-4.1 libsoup3 \
  wayland wayland-protocols libx11 libxcb libxkbcommon libxkbcommon-x11 libxrandr \
  fontconfig freetype2 mesa ffmpeg vulkan-headers vulkan-icd-loader vulkan-intel \
  shaderc python python-jsonschema
cargo fetch --locked
cargo build --workspace --locked
./target/debug/lectureright
```

Keep `lectureright-auth` alongside `lectureright`. The helper runs GTK in a separate process. A usable graphical session is required for interactive tests. After provisioning, run `./scripts/check-release` for the locked offline build, all-target check, formatting, Clippy with warnings denied, tests and generated schema fixtures. For an optimized build run `cargo build --workspace --release --locked --offline`. To repeat the disposable storage and warm model hash measurements, run `cargo run --release --locked --offline -p lectureright-core --example measure`.

Run `cargo audit` separately with network access and review warnings as well as vulnerabilities. See [verification and outstanding release checks](REMEDIATION.md#batch-10--establish-release-safeguards). Never run all ignored tests indiscriminately. Live SSO, paginated browsing, model downloads, real transcription and paid generation require their own environment and authorization.

The bundled Inter files are copyright 2016 The Inter Project Authors. They are distributed under the [SIL Open Font License 1.1](assets/fonts/OFL.txt). Include that copyright and the full license with binary packages, for example in the package's licenses directory. Keep the fonts bundled with the application. See the [upstream license](https://github.com/rsms/inter/blob/master/LICENSE.txt) for modification, naming and redistribution terms.

## Accounts and local data

LectureRight only sends session cookies to the selected HTTPS tenant. Enter its DNS hostname without a path, port or credentials. Verify custom hosts before approving the prompt, including when restarting with a saved custom session. The sign-in window may visit your identity provider. The app checks the returned tenant and verifies access with a lecture fetch before accepting credentials. An empty result is valid. A network outage leaves saved credentials available for retry. Signing out clears remote data and cancels authenticated generation. It keeps local notes available across accounts. If disk cleanup fails, check the warning before restarting.

The data directory is `$XDG_DATA_HOME/lectureright`, normally `~/.local/share/lectureright`. It contains `settings.json`, private plaintext `session.json`, `library.json`, `notes/<module>/*.lrnote.json` and `transcripts/*.txt`. An interrupted credential change can leave a `session.revoked` marker that prevents automatic reuse. Never share these files for debugging. Back up the full directory privately with the app closed. Another writer may temporarily make the library busy.

- Leave `pending.json` in place. The next access rolls back an interrupted save or retries committed cleanup. If cleanup is blocked, restore write access and reopen the app.
- For a damaged or missing index, close the app, preserve the directory and run `lectureright --recover-library`. It rebuilds from readable notes and archives the damaged index. It cannot infer progress, empty folders or original ordering. Conflicting copies and unresolved transactions require inspection.
- For the duplicate module ID warning, run `lectureright --repair-modules` with the app closed. This separates folders by stored metadata and preserves existing unique IDs. Reopen and check filing, especially for indistinguishable names. Older progress without a unique source remains in the index as `session:<id>` or `unassigned:<id>`. New completion records include the host.

Use **Load more lectures** to extend the local search results. Quick Switcher searches all loaded pages and opens the latest saved note for that host and lecture. Regenerating from a reader replaces precisely that note. Existing duplicates stay available. Cancellation is available until the application begins the serialized storage commit. Moving or deleting the target during generation stops the replacement.

## AI transport and coverage

Open **Settings → Local CLI Agent** to choose an installed Antigravity (`agy`), Codex (`codex`), Claude Code (`claude`), Gemini CLI (`gemini`), Pi (`pi`), or OpenCode (`opencode`). Rescan after installing a CLI. Use the Model combobox to select a model, enter a custom model ID, or leave it empty to use the CLI's configured default. For Codex, the model selector includes `model:effort` choices, and GPT model IDs with an effort suffix such as `gpt-6.2-sol-medium` are also accepted. Save & Close persists both selections. Existing Antigravity settings are migrated automatically.

Model choices come from CLI model-list commands for Antigravity, Codex, Gemini CLI, Pi and OpenCode, with a local cache fallback for older Codex versions and Claude Code's model aliases. The available models depend on the agent's installed version and configured account. Sign in to your chosen CLI and ensure it supports non-interactive generation. LectureRight passes the transcript and repair requests over stdin and validates the structured note before saving. Check your institution's policy and your CLI's retention and billing settings.

A note marked **Partial coverage** used only part of the source. The app limits transcript input to 110,000 UTF-8 bytes and the whole prompt to 120,000 bytes. The cached transcript remains complete. If a repair request would exceed the prompt budget, generation fails without saving a partial repair. These budgets do not guarantee that a model can use its entire input.

The optional standalone Whisper executable accepts vocabulary through `--prompt`, which can expose title, module and glossary terms to local process inspection. Use the bundled worker for private stdin vocabulary. If you installed the optional backend, move `lectureright/bin/whisper-cli` out of the data directory to select the bundled worker. Both paths retain the vocabulary prompt.

## Keyboard Shortcuts

- `Ctrl+K` — Open Quick Switcher (modules, notes, headings, glossary, commands)
- `Ctrl+B` — Toggle Module Sidebar
- `Ctrl+,` — Open Settings
- `Esc` — Close active modal

## Workspace Layout

- `crates/ui` — Domain-agnostic Sonora GPUI design system
- `crates/core` — `StudyNote` AST, LaTeX math parser, layered diagram layout, Panopto client, CLI agent runners, XDG storage
- `crates/state` — GPUI `Entity` state and Tokio async orchestration
- `crates/views` — Title bar, module sidebar, ReCap browser, custom note reader, modals
- `crates/auth-helper` — Isolated GTK3 + WebKitGTK SSO sign-in binary (`lectureright-auth`)
- `crates/app` — Main `lectureright` GPUI entry point

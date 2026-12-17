# LectureRight — Independent engineering audit

**Audited revision:** `8180b64` · **Scope:** Six Rust workspace crates, build configuration, installer, dependencies, tests and documentation. **Method:** Read-only source review, offline workspace tests, and isolated experiments against the compiled core library. No implementation changes were made or committed. Effort estimates are for one engineer and overlap across findings.

## Executive summary

**LectureRight needs stabilisation before it is ready to serve as a user's primary study-note library.** The audit reproduced three distinct ways notes can be lost or become inaccessible: a failed move deletes the original, a damaged index is replaced with sample data, and a write from a stale library snapshot removes newer entries. All 38 default tests passed. Address storage and recovery first, then generation and session lifecycle; optimise the reader based on profiling. No P0 was established. This report contains **8 P1, 12 P2 and 5 P3 findings**.

Keep the existing UI and crate boundaries. LectureRight is a Linux Rust 2024 application built on GPUI. `app` starts the UI, `state` coordinates GPUI and Tokio, `views` renders the browser and note reader using `ui`, and `core` handles Panopto, transcription, generation and XDG file storage. A separate GTK3/WebKitGTK `auth-helper` handles university SSO. FFmpeg extracts audio, Whisper transcribes it locally, and `agy` sends the transcript to Gemini for structured notes. The audit traced startup and recovery, sign-in and refresh, generation and cancellation, library mutations, and reader and Quick Switcher navigation. Preserve the isolated auth helper, checksummed model downloads, disabled redirects on Panopto API calls, managed temporary audio, omission of signed media URLs from FFmpeg command-line arguments, and the document AST shared by generation and rendering.

**Severity:** P0 critical; P1 high (data loss, privacy, or serious workflow failure); P2 medium (material correctness, reliability or performance); P3 low. Runtime observations, static findings, and unmeasured performance concerns are distinguished below.

## P1 — High priority

### LR-001 — Failed note moves can delete the original

- **Locations:** `crates/core/src/storage.rs:243–273,314–324`; `crates/state/src/app_state.rs:969–1005`.
- **Root cause and evidence:** `save_note()` removes the source before creating or writing the destination and before updating the index. In a disposable library with an unavailable destination, the move returned an error and the original was no longer readable.
- **Impact:** Permanent loss of note content and an index entry pointing at a missing file.
- **Recommendation:** Stage the destination in a same-directory temporary file, atomically publish it, commit the index, and only then clean up the original. Inject destination-creation, write and index-commit failures in regression tests.
- **Effort:** 1–2 days. **Regression risk:** Medium. **Confidence:** Very high; reproduced.

### LR-002 — Startup replaces damaged indexes with sample data

- **Locations:** `crates/core/src/storage.rs:216–240`; `crates/state/src/app_state.rs:186–207`.
- **Root cause and evidence:** `load_library()` collapses missing files, read errors and invalid JSON to an empty index. Startup then seeds the sample. After intentionally corrupting a disposable index, startup initialisation rewrote it with the Dijkstra sample as the only indexed note. Original files remained on disk. The same empty-library test seeds the sample again after a user intentionally deletes all notes.
- **Impact:** Existing notes become inaccessible from the UI; module associations and completion data can be lost; overwriting the damaged index complicates recovery.
- **Recommendation:** Distinguish missing, valid-empty, corrupt and unreadable indexes. Seed only on a genuinely new installation. Preserve damaged data, keep a last-known-good index, and offer explicit reconstruction from note files.
- **Effort:** 2–4 days. **Regression risk:** Medium. **Confidence:** Very high; corruption case reproduced.

### LR-003 — Whole-index writes are neither atomic nor protected against stale writers

- **Locations:** `crates/core/src/storage.rs:183–205,225–273,293–353`; `crates/state/src/app_state.rs:355–366`.
- **Root cause and evidence:** Direct `fs::write()` calls replace JSON files in place; related note, transcript and index updates are not coordinated. Completion saves the in-memory index wholesale. In a disposable experiment, saving progress from an older snapshot after adding a note made the newer note inaccessible.
- **Impact:** Separate instances can silently discard each other's changes. Interrupted writes can leave invalid JSON or mismatched files and metadata. Rolling back completion in memory does not repair a partial disk write.
- **Recommendation:** Centralise mutations, reload the latest index under a lock (or enforce a single writer), and use durable atomic file replacement. Define recovery for interrupted multi-file operations. The existing file layout can be retained; a database migration is not required.
- **Effort:** 3–6 days. **Regression risk:** Medium–high. **Confidence:** Very high; stale-write case reproduced, crash consistency assessed statically.

### LR-004 — Sensitive files lack restrictive permissions at creation

- **Locations:** `crates/core/src/storage.rs:134–145,195–205,225–229,259–266,453–475`; `README.md:10`.
- **Root cause and evidence:** A new session file is written before it is changed to `0600`; the test checks only final mode. Notes, transcripts and the index rely on the umask. A disposable store under umask `022` created those files with `0644` permissions.
- **Impact:** Other local users may be able to read student material or newly written session data if parent directories are traversable. Actual access to existing user data was not tested.
- **Recommendation:** Create the application directory with `0700` and sensitive files with `0600` from the outset, including temporary replacement files. Plan a migration for existing permissions; consider an OS credential store separately.
- **Effort:** 0.5–1.5 days. **Regression risk:** Low. **Confidence:** Very high; ordinary file modes measured, credential creation ordering inspected.

### LR-005 — Cancelled regeneration can overwrite newer state; repair attempts lose cancellation

- **Locations:** `crates/state/src/app_state.rs:722–800,879–966`; `crates/core/src/generator.rs:115–151,240–260`.
- **Root cause and evidence:** Fresh generation checks the completing job's ID; regeneration does not. If job A is cancelled and job B starts before A's callback runs, A can clear B's state or save an obsolete note. `run_agy_once()` also takes the cancellation receiver on its first call, leaving a later repair attempt without it.
- **Impact:** Cancelled results may alter the library or reader route. New jobs may lose progress and cancellation controls. Repair can continue using external resources after cancellation.
- **Recommendation:** Share a lifecycle across generation entry points. Check job ownership before saving, routing or clearing state; carry one cancellation token through all stages, including repair. Test cancel-then-restart and cancel-during-repair interleavings with a fake CLI.
- **Effort:** 2–3 days. **Regression risk:** Medium. **Confidence:** High; static execution-path analysis.

### LR-006 — Regeneration appends a duplicate and ReCap can reopen stale notes

- **Locations:** `crates/core/src/generator.rs:151–184`; `crates/core/src/storage.rs:107–110,269–272`; `crates/state/src/app_state.rs:896–929`; `crates/views/src/recap_browser.rs:397–440`; `crates/views/src/reader/mod.rs:152–161`.
- **Root cause and evidence:** Generation always assigns a fresh UUID. Storage only replaces a matching note ID, while ReCap finds the first note matching a lecture session. After regeneration appends a new note, ReCap can keep selecting the old one.
- **Impact:** Users may study an outdated version. Duplicate notes and transcripts accumulate under an action labelled “Regenerate.”
- **Recommendation:** Preserve logical note identity when regenerating and retain the previous version until the new one commits. Make saving a separate version explicit, and handle existing duplicates non-destructively.
- **Effort:** 1–3 days. **Regression risk:** Medium. **Confidence:** Very high; static path analysis.

### LR-007 — Sign-out and session expiry leave inconsistent state

- **Locations:** `crates/state/src/app_state.rs:186–198,499–532,552–633`; `crates/core/src/storage.rs:208–214`.
- **Root cause and evidence:** The sign-out path discards the result of `clear_session()`. Expiry marks `auth` signed out but retains the session in memory and on disk. Outstanding refresh callbacks accept results without checking whether the initiating session is still active.
- **Impact:** Sign-out can report success while credentials remain available on restart. Late responses can repopulate old lecture metadata after sign-out or an account change.
- **Recommendation:** Use one authoritative session lifecycle. Surface deletion failures, invalidate pending work on account change, and clear session-specific lecture caches, filters and diagnostics together. Verify credentials before marking the session authenticated.
- **Effort:** 2–4 days. **Regression risk:** Medium. **Confidence:** High; static path analysis.

### LR-008 — Transcript truncation is undisclosed and process arguments contain lecture content

- **Locations:** `crates/core/src/generator.rs:42–62,66–104,209–233`; `README.md:3,26–28`.
- **Root cause and evidence:** The generator caps transcripts at 110,000 bytes and passes the bounded result as an argument to `agy --print`. The model gets a truncation marker, but the user gets no corresponding warning. The installed CLI advertises structured stdin input; compatibility with this workflow was not tested.
- **Impact:** Notes can silently omit the end of long lectures. Lecture content can be visible to process inspection or monitoring, depending on host permissions.
- **Recommendation:** Verify and adopt a supported stdin transport. Handle model context separately: use section-aware chunking and synthesis where necessary, or show a clear partial-coverage warning. Test both long transcripts and multibyte truncation boundaries.
- **Effort:** 2–5 days. **Regression risk:** Medium. **Confidence:** Very high for current behaviour.

## P2 — Medium priority

### LR-009 — Module renames repeat whole-index parsing on the UI thread

- **Locations:** `crates/core/src/storage.rs:216–223,276–287,327–353`; `crates/state/src/app_state.rs:1007–1034`.
- **Root cause and evidence:** The rename loop calls `load_note()` for each affected note. Each call deserialises and sorts the entire index. In a disposable debug-library benchmark using sample-note copies, a rename took **83.2 ms for 51 notes** (41,711-byte index), **233.5 ms for 101** (82,461 bytes), and **880.2 ms for 201** (164,061 bytes).
- **Impact:** Approximately quadratic repeated work as a module grows; the synchronous call can freeze the interface. These are single-run development measurements, not production latency estimates.
- **Recommendation:** Resolve paths from the already-loaded summaries, perform bulk I/O off the UI thread, and publish one resulting state update.
- **Effort:** 0.5–1.5 days. **Regression risk:** Low–medium. **Confidence:** Very high; measured.

### LR-010 — Distinct module names can share one internal identifier

- **Locations:** `crates/core/src/storage.rs:163–173,357–385,412–429`.
- **Root cause and evidence:** Module IDs come from `slugify()` without a uniqueness check. Saving notes to `A+B` and `A B` produced two module entries with ID `a-b`. Names with no ASCII letters or digits can also converge on `general`.
- **Impact:** Modules share directory and lookup identities; grouping and renaming become ambiguous.
- **Recommendation:** Separate display names from internal IDs using UUIDs or check and allocate a unique suffix. Preserve existing paths and test migration with colliding names.
- **Effort:** 1–2 days. **Regression risk:** Medium. **Confidence:** Very high; reproduced.

### LR-011 — Delete and rename report success despite underlying I/O failures

- **Locations:** `crates/core/src/storage.rs:293–309,342–352`; `crates/state/src/app_state.rs:1036–1053`; `crates/views/src/reader/mod.rs:164–172`.
- **Root cause and evidence:** Delete ignores note and transcript removal failures; rename ignores note read or write failures while updating index metadata. The reader's delete button invokes permanent deletion directly.
- **Impact:** Files can survive a reported deletion, metadata can disagree with document contents, and an accidental click can permanently remove a note.
- **Recommendation:** Propagate meaningful I/O failures, coordinate file and index changes, and provide lightweight confirmation or undo for permanent deletion.
- **Effort:** 1–2 days. **Regression risk:** Low–medium. **Confidence:** Very high; static review.

### LR-012 — Generation schema accepts blocks the Rust AST rejects

- **Locations:** `crates/core/src/note/ast.rs:59–131,331–396,743–748`; `crates/core/src/generator.rs:124–143`.
- **Root cause and evidence:** Most block variants only require `type` in the schema. A `code_block` without `language` or `code` is schema-valid but not deserialisable; a `null` callout title also conflicts with a required Rust string. The existing schema test only checks shallow structure.
- **Impact:** A compliant model output can trigger another AI request or fail generation outright.
- **Recommendation:** Require fields per block variant using discriminated schemas and validate valid and invalid fixtures against both JSON Schema and Serde.
- **Effort:** 1–3 days. **Regression risk:** Medium. **Confidence:** Very high.

### LR-013 — Hardcoded result limits hide lectures and modules

- **Locations:** `crates/state/src/app_state.rs:595–598,1113–1127,1166–1167`; `crates/core/src/panopto.rs:185–209`; `crates/views/src/recap_browser.rs:166–179`.
- **Root cause and evidence:** ReCap requests only page zero, with `maxResults: 150`. Quick Switcher searches only the first 40 cached lectures, taking them before filtering. The module selector displays the first eight modules.
- **Impact:** Older lectures and some modules can be undiscoverable; even a unique Quick Switcher match outside the first 40 is omitted without explanation.
- **Recommendation:** Add pagination or explicit load-more, filter before limiting search results, and offer a scrollable module selector or overflow control.
- **Effort:** 1–3 days. **Regression risk:** Low–medium. **Confidence:** Very high for the client limits; live pagination not verified.

### LR-014 — Section navigation guesses offsets and ignores Quick Switcher targets

- **Locations:** `crates/state/src/app_state.rs:323–352,1083–1109`; `crates/views/src/modals.rs:84–88`; `crates/views/src/reader/mod.rs:244–303`; `crates/views/src/shell.rs:70–72`.
- **Root cause and evidence:** Outline links use fixed estimates such as `260 + i × 520` pixels, regardless of content or wrapping. `active_section_target` is set and reset, but has no reader-side consumer. Scroll state is shared across notes.
- **Impact:** The outline may land at the wrong section, and selecting a heading or glossary result can open the right note without jumping to the result.
- **Recommendation:** Resolve navigation through measured layout positions or anchors after layout. Reset or deliberately restore scroll on note changes. Test navigation after resizing and font changes.
- **Effort:** 2–3 days. **Regression risk:** Medium. **Confidence:** Very high; static review.

### LR-015 — Reader rerenders rebuild derived document content

- **Locations:** `crates/views/src/reader/mod.rs:29–45,186–232`; `crates/views/src/reader/blocks.rs:24–26`; `crates/views/src/reader/code.rs:35–68`; `crates/views/src/reader/math.rs:13–22`; `crates/views/src/reader/diagram.rs:42–45`; `crates/core/src/note/export.rs:42–52`; `crates/views/src/shell.rs:57–65`.
- **Root cause and evidence:** Reader construction clones the note twice, rebuilds all blocks, re-highlights code, parses maths, lays out diagrams and emits temporary Markdown to count reading time. The shell observes broad state changes.
- **Impact:** Work scales with document complexity; actual frame-time, CPU and battery cost are unmeasured. Long, rich notes are the likely worst case.
- **Recommendation:** Share immutable note data; calculate reading time on change and export Markdown on demand. Cache parsing, highlighting and layout with appropriate invalidation. Narrow reader updates before considering viewport virtualisation.
- **Effort:** 3–6 days. **Regression risk:** Medium. **Confidence:** High for repeated work; medium for perceived impact.

### LR-016 — Whisper and `agy` have no execution deadline

- **Locations:** `crates/core/src/generator.rs:219–260`; `crates/core/src/transcription.rs:105–136,147–172`; `crates/core/src/panopto.rs:543–546`.
- **Root cause and evidence:** FFmpeg has a one-hour timeout; the two Whisper paths and `agy` wait for process completion without an equivalent deadline. The installed `agy` advertises `--print-timeout`, defaulting to no time limit.
- **Impact:** A hung process can leave generation active indefinitely and retain system resources.
- **Recommendation:** Apply stage-specific deadlines; distinguish timeout, cancellation and process failure. Terminate and reap children in failure paths. Test with an unresponsive fake process.
- **Effort:** 1–2 days. **Regression risk:** Low–medium. **Confidence:** Very high.

### LR-017 — The bundled Whisper worker retains a full lecture sample buffer

- **Locations:** `crates/core/src/transcription.rs:177–199,208–220`; `crates/core/src/panopto.rs:518–526`.
- **Root cause and evidence:** The worker reads the entire 16 kHz mono WAV into a `Vec<f32>` before VAD. VAD compacts the samples and truncates the vector without reducing capacity. At 64,000 bytes per second, raw samples alone occupy about 110 MiB for 30 minutes, 220 MiB for 60 minutes, and 439 MiB for two hours, excluding the model, vector excess capacity and backend buffers.
- **Impact:** Memory pressure on long lectures and low-memory machines. Peak RSS was not measured.
- **Recommendation:** Profile typical and long lectures, then consider reserving from WAV metadata, releasing substantial unused capacity after VAD, and reporting resource failures clearly. Consider bounded chunking only if measured memory savings justify transcription-quality and complexity trade-offs.
- **Effort:** 1–2 days for basic changes; 4–8 days for chunking. **Regression risk:** Low for allocation changes; medium–high for chunking. **Confidence:** High for the memory calculation.

### LR-018 — Cached models are fully rehashed for every generation

- **Locations:** `crates/core/src/transcription.rs:48–82`; `crates/state/src/app_state.rs:699–706`; `README.md:28`.
- **Root cause and evidence:** Each generation calls `prepare_models()`, which hashes the entire contents of both cached model files. The documented combined size is about 183 MiB, or about 1.8 GiB of hashing input over ten jobs. The OS page cache may satisfy repeated file access, so this is not a measure of physical I/O.
- **Impact:** Unnecessary processing at generation start; latency and battery costs have not been measured.
- **Recommendation:** Cache successful verification within a process and invalidate it when model identity, metadata or expected digest changes. Continue cryptographic verification for downloads and changed files.
- **Effort:** 0.5–1 day. **Regression risk:** Low–medium. **Confidence:** Very high.

### LR-019 — Host validation and SSO completion detection are too permissive

- **Locations:** `crates/auth-helper/src/main.rs:45–57,131–146`; `crates/core/src/panopto.rs:549–560`; `crates/state/src/app_state.rs:542–567`; `crates/views/src/modals.rs:146–199`.
- **Root cause and evidence:** The helper and core independently trim host strings. The helper checks whether the full navigation URL *contains* the configured hostname rather than comparing origins. The manual fallback persists a nonempty cookie before verifying the session.
- **Impact:** Misconfiguration can produce incorrect sign-in behaviour, false completion detection, or cookie association with an unintended destination. No end-to-end credential compromise was established.
- **Recommendation:** Share a canonical HTTPS origin validation policy, reject unexpected URL components, and make non-default tenants explicit. Verify manually supplied credentials before saving them.
- **Effort:** 1–2 days. **Regression risk:** Low–medium. **Confidence:** High; static review.

### LR-020 — Automated tests omit the critical application workflows

- **Locations:** `crates/core/src/storage.rs:432–491`; `crates/core/src/generator.rs:346–431`; `crates/core/src/note/ast.rs:731–748`; `crates/core/src/transcription.rs:245–293`; `crates/state/src/app_state.rs:186–1181`; `crates/views/src/shell.rs:31–299`; `README.md:36–44`; repository root (no tracked CI workflow).
- **Root cause and evidence:** Core has 23 passing tests and 4 ignored tests; UI has 15 passing tests. App, state, views and auth-helper have none. The permissions and schema tests cover final mode and shallow structure, not the failure modes in this report. All default tests passed even though storage failures reproduced independently.
- **Impact:** Passing tests do not establish note durability, correct cancellation, sign-out, regeneration, or navigation.
- **Recommendation:** Add fault-injection tests with disposable libraries; fake `agy`, Whisper, FFmpeg and auth-helper processes; and sanitised Panopto fixtures. Gate formatting, compilation, Clippy and offline regressions in CI. Keep live university and paid-model tests opt-in.
- **Effort:** 3–6 days for an initial gate. **Regression risk:** Low. **Confidence:** Very high.

## P3 — Lower priority

### LR-021 — Markdown and Mermaid exports can lose content semantics

- **Locations:** `crates/core/src/note/export.rs:106–181,210–219,244–253`.
- **Root cause and evidence:** Raw interpolation leaves table pipes unescaped, uses fixed code fences and single backticks, and renders edges with the same arrows regardless of stored style.
- **Impact:** Notes with embedded delimiters can export as malformed Markdown; exported diagrams may differ from the reader.
- **Recommendation:** Escape per context, choose fence lengths from literal content, preserve supported edge styles, and test delimiter-heavy fixtures.
- **Effort:** 0.5–1.5 days. **Regression risk:** Low. **Confidence:** High.

### LR-022 — Failed repair attempts leave temporary schema files

- **Locations:** `crates/core/src/generator.rs:112–151,187–200`.
- **Root cause and evidence:** Error propagation from repair execution or parsing can return before manual schema cleanup.
- **Impact:** Failed jobs can leave schema files in the temporary directory. These files contain the schema, not the lecture transcript.
- **Recommendation:** Use the existing `tempfile` dependency and manage the file's lifetime across both attempts with RAII.
- **Effort:** 1–2 hours. **Regression risk:** Low. **Confidence:** Very high.

### LR-023 — Unused caption and verification paths add maintenance surface

- **Locations:** `crates/core/src/panopto.rs:179–182,613–758,853–875`; `crates/core/src/note/ast.rs:470,721–729`.
- **Root cause and evidence:** The caption parser is covered by tests but not called by the active transcription path. `verify_session()` has no caller in the sign-in lifecycle. `StrExt::relax_str()` wraps a standard string conversion for one sample-note occurrence.
- **Impact:** Maintenance surface and coverage that can be mistaken for coverage of production workflows.
- **Recommendation:** Use `verify_session()` for credential validation. Confirm caption support plans before isolating or retiring the parser. Replace the single-use conversion wrapper opportunistically.
- **Effort:** 0.5–1 day. **Regression risk:** Low. **Confidence:** Very high.

### LR-024 — Settings failures are silent and theme transitions can overlap

- **Locations:** `crates/state/src/app_state.rs:422–445`; `crates/ui/src/theme.rs:270–305`; `crates/views/src/modals.rs:381–388,422–583`.
- **Root cause and evidence:** Settings writes ignore errors. Every animated theme change starts a detached 320 ms loop that can keep writing the global theme after newer settings are applied.
- **Impact:** Preferences can appear saved and revert on restart. Rapid changes can briefly apply an outdated theme.
- **Recommendation:** Surface failed settings writes and invalidate outdated transitions while preserving the existing crossfade and reduced-motion behaviour.
- **Effort:** 0.5–1 day. **Regression risk:** Low. **Confidence:** High.

### LR-025 — Build prerequisites and dependency assurance are incomplete

- **Locations:** `README.md:30–45`; `Cargo.toml:16–45`; `crates/auth-helper/Cargo.toml:10–16`; `crates/core/Cargo.toml:6–21`; `scripts/install-whisper:1–14`; `Cargo.lock:2599–2600,6748–6749,7022–7023`.
- **Root cause and evidence:** Build instructions focus on Whisper/Vulkan but do not enumerate GTK3, WebKitGTK and GPUI Linux backend prerequisites. No tracked clean-environment or dependency advisory checks were found. `cargo fmt --all -- --check` reported differences in 13 files.
- **Impact:** Build success on a preconfigured workstation does not assure reliable installation or release elsewhere. Dependency advisories may go unnoticed.
- **Recommendation:** Document supported native build/runtime prerequisites and `agy` versions or capabilities. Add a clean locked build and advisory checks; establish formatting as a separate baseline. Verify embedded font licences and redistribution notices before publishing binaries.
- **Effort:** 0.5–2 days. **Regression risk:** Low. **Confidence:** High for observed gaps; redistribution licensing not verified.

## Verification and coverage

| Check | Result |
|---|---|
| `cargo test --workspace --locked --offline` | 38 passed, 4 ignored; no failures. The ignored cases cover live Panopto audio, model downloads, external Whisper transcription and real `agy` generation. |
| `cargo fmt --all -- --check` | Formatting differences in 13 files. |
| Workspace Clippy | Incomplete; timed out. No clean Clippy result is claimed. |
| `bash -n scripts/install-whisper` | Passed; installer was not run. |
| Cargo manifests, metadata, dependency tree | All seven manifests inspected; selected versions and duplicate dependencies checked. The lockfile contains 768 package records, including workspace packages. |
| Advisory scan | Not run; `cargo-audit` was unavailable. |
| Disposable storage experiments | Reproduced destructive failed move, sample reseeding over a corrupt index, loss of note access after stale progress save, duplicate module IDs, and `0644` ordinary data files under umask `022`. |
| Storage benchmark | Debug build: approximately 83, 234 and 880 ms at 51, 101 and 201 notes respectively. |
| Working tree | Clean before and after the original audit; this report is documentation only. |

**Coverage:** 63 tracked files at the audited revision, including 46 Rust files (14,137 lines), 7 manifests, an installer and 5 fonts. All Rust files were included in source inspection. Review was deepest in storage, state, authentication and generation. Reader, browser, AST, export, maths, diagram, scrolling, animation and reusable UI were reviewed at source level; not every visual component or mathematical branch received an exhaustive semantic review. The README was reviewed, the design specification selectively cross-checked, and fonts inspected for inventory/selected metadata only. No specialist subagent was available; findings were reviewed directly.

**Not verified:** Live Newcastle SSO/MFA, authenticated Panopto behaviour and lecture downloads, paid AI generation, real Whisper accuracy, Vulkan/CPU comparisons, release-build performance, clean installation on another machine, visual or assistive-technology behaviour, idle wakeups or battery drain, long-duration leaks, third-party source or current advisory databases, Git-history secret scanning, and font redistribution licensing. No production credential was identified in reviewed first-party source; this is not a comprehensive secret scan or a security certification.

### Performance and dependency follow-up

Measure release startup with a large library, idle wakeups, reader frame time for code/maths/diagram-heavy notes, long-lecture peak RSS and stage timings, and bulk library updates. Use these baselines before changing visual effects, virtualising the reader or introducing chunked transcription. No major direct dependency was shown to be expendable without sacrificing functionality: keep GPUI, Tokio/Reqwest, Serde, Whisper, and the isolated GTK/WebKitGTK helper; cache work done by Syntect rather than replacing it on assumption. Evaluate native build time, binary size, shared-library availability and helper memory before changing dependencies. Keep cryptographic model verification and introduce routine dependency advisory checks.

## Prioritised remediation roadmap

### Quick wins

| Priority | Change | Initial effort |
|---|---|---|
| 1 | Keep the original note until the destination commits (LR-001) | 0.5–1 day |
| 2 | Stop treating malformed indexes as new libraries (LR-002) | 0.5–1 day |
| 3 | Restrict data permissions at creation (LR-004) | 0.5–1 day |
| 4 | Guard regeneration callbacks by job ID (LR-005) | 2–4 hours |
| 5 | Report sign-out persistence errors (LR-007) | 2–4 hours |
| 6 | Reuse the loaded index for module renames (LR-009) | 0.5–1 day |
| 7 | Filter lecture search before imposing a result limit (LR-013) | 1–2 hours |
| 8 | Set an AI execution deadline (LR-016) | 0.5 day |
| 9 | Cache verified models during a session (LR-018) | 0.5–1 day |
| 10 | Manage temporary schemas with RAII (LR-022) | 1–2 hours |
| 11 | Remove the single-use conversion wrapper opportunistically (LR-023) | Under 1 hour |
| 12 | Establish formatting and basic CI checks (LR-025) | 0.5–1 day |

### Substantial work, in execution order

1. **Protect user data first** — atomic storage, locking and recovery (LR-001–003, LR-010–011; 5–9 days), plus private file creation (LR-004). Add regression tests in this phase. **Exit:** failed saves preserve valid data, corruption never triggers silent replacement, stale updates cannot drop newer entries, and sensitive data is private from creation.
2. **Make generation and authentication deterministic** — shared generation lifecycle (LR-005–006, LR-016; 3–5 days), authoritative session lifecycle (LR-007, LR-019; 2–4 days), transcript transport and completeness (LR-008; 2–5 days), and schema contracts (LR-012). **Exit:** stale jobs cannot publish, regeneration selects current content, sign-out is accurately reported, external jobs are bounded, and transcript omissions are not silent.
3. **Improve responsiveness and navigation** — eliminate repeat index reads, add lecture pagination, and use real section anchors and reader caches (LR-009, LR-013–015; 4–7 days for reader work). Address repeated hashing (LR-018) and measure memory before deciding on chunked transcription (LR-017; 4–8 days if warranted). **Exit:** bulk I/O does not block the UI, lectures are discoverable, anchors land correctly, and performance gains are measured.
4. **Finish release safeguards** — expand offline CI and integration fixtures (LR-020; 3–6 days), fix export and temporary-file behaviour, retire confirmed unused code, coordinate settings updates, and document prerequisites, recovery and dependency checks (LR-021–025). **Exit:** reproducible clean builds, routine advisories, documented recovery, and no known P1 findings.

Use ordinary Rust modules to separate session handling, generation coordination, storage operations and presentation state. The evidence for extraction is duplicated lifecycle logic with different behaviour, not the size of `AppState` by itself. There is no compelling case for a new application framework, storage backend or rendering system. **Planning allowance:** roughly four to seven engineer-weeks for prioritised stabilisation, subject to live integration testing and profiling. No recommendation has been implemented.

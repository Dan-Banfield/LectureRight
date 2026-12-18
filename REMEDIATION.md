# LectureRight — Verified remediation plan

**Reviewed revision:** `8180b64` · **Source audit:** [AUDIT.md](AUDIT.md) · **Status:** Batches 0 and 1 complete · Batch 2 next

## Decision

Protect the existing library before changing how regeneration replaces notes. In parallel, make cancellation reliable and prevent stale authentication callbacks from publishing results. Retain the JSON storage format, GPUI reader, Sonora design system and existing crate boundaries. Treat performance work as conditional on release-build measurements.

No P0 was established. The reproducible storage failures are release blockers for use as a primary study-note library. The plan covers all 25 audit findings and six additional issues identified during independent review.

## Evidence and limits

The independent review inspected the relevant source paths, ran the locked offline workspace tests, built the core crate and exercised the compiled library against disposable storage. It did not use a real user library or credentials.

| Check at `8180b64` | Result |
|---|---|
| `cargo test --workspace --locked --offline` | 38 passed, 4 ignored, 0 failed. Core: 23 passed; UI: 15 passed; app, state, views and auth helper: no tests. |
| `cargo build --locked --offline -p lectureright-core` | Passed |
| `cargo fmt --all -- --check` | Differences in 13 files |
| `bash -n scripts/install-whisper` | Passed; installer not executed |
| Disposable failed move | Destination creation failed and the original became unreadable. |
| Corrupt index and intentional empty library | Both initialisations produced the Dijkstra sample. |
| Stale progress save | A previously added note disappeared from the index. |
| Permissions under umask `022` | Index `0644`; notes and transcript directories `0755`. Session write precedes `chmod` in source. |
| Colliding module names | `A+B` and `A B` both received `a-b`. |
| Installed `agy --help` | Structured stdin requires `stream-json` output; print timeout defaults to unlimited. Protocol compatibility was not tested. |

Live SSO/MFA, authenticated pagination, paid AI generation, real transcription quality, graphical interaction, release performance, clean installation, advisory databases and font redistribution terms remain unverified. `cargo-audit` was unavailable. No clean Clippy result is claimed. Acceptance criteria below describe future tests, not results already obtained.

## Finding dispositions

**21 confirmed, 4 partially confirmed, 0 false positives, 0 insufficient evidence.** Partial confirmation means the code behaviour exists, but the claimed impact or need for the proposed change is not established. P1 denotes high impact, P2 material correctness or reliability issues, and P3 bounded defects or conditional work. Batch numbers identify shared fixes, not independent projects.

Paths below are relative to `crates/<crate>/src/`, with line numbers from the reviewed revision. `state` refers to `state/src/app_state.rs`.

| ID | Verdict | Priority | Evidence and remedy assessment | Batch |
|---|---|---|---|---|
| LR-001 | Confirmed | P1 | `core/storage.rs:243–273,314–324`: move removes the source first. Keep it until destination and index commit; distinguish cleanup failure from commit failure. | 1 |
| LR-002 | Confirmed | P1 | `core/storage.rs:216–240`, `state:186–207`: failed reads become empty libraries. Protect every mutation, not only startup. Missing index plus existing notes is not a fresh install. | 1 |
| LR-003 | Confirmed | P1 | `core/storage.rs:225–353`, `state:355–366`: direct writes and stale whole-index saves are separate hazards. Atomic replacement needs writer coordination and multi-file recovery. | 1 |
| LR-004 | Confirmed | P1 credentials / P2 notes | `core/storage.rs:134–145,195–205,259–266`: use private creation, not post-write permission changes. Actual cross-user access depends on parent directories. | 1 |
| LR-005 | Confirmed | P1 | `state:793–800,879–966`, `core/generator.rs:115–151,240–260`: regeneration lacks ownership checks and repair loses cancellation. Cover every callback and the commit boundary. | 4 |
| LR-006 | Confirmed | P2 | `core/generator.rs:153–184`, `core/storage.rs:107–110,269–272`, `views/recap_browser.rs:397–440`: new UUID plus first-match lookup can reopen stale notes. Both versions generally survive. Do not overwrite until storage is safe. | 5 |
| LR-007 | Confirmed | P1 | `state:186–198,499–656`: expiry, persistence and callbacks disagree about the active session. Separate offline failures from invalid credentials. | 3 |
| LR-008 | Confirmed | P1 | `core/generator.rs:42–62,209–233`: transcript and prompt caps are 110,000 and 120,000 bytes. UTF-8 boundaries are protected, coverage and argv privacy are not. Stdin requires protocol validation. | 6 |
| LR-009 | Confirmed | P2 | `core/storage.rs:276–287,327–353`, `state:1007–1034`: rename reparses the index for each note. Reuse summaries before adding concurrency. Original debug timings are not release targets. | 2 |
| LR-010 | Confirmed | P2 | `core/storage.rs:357–385,412–429`: slug collisions affect grouping and lookup. Allocate unused suffixes; avoid wholesale UUID migration. | 2 |
| LR-011 | Confirmed | P1 destructive ordering / P2 feedback | `core/storage.rs:293–309,342–352`, `views/reader/mod.rs:164–172`: delete removes files before index commit; both operations hide errors. Error propagation alone cannot restore deleted files. | 2 |
| LR-012 | Confirmed | P2 | `core/note/ast.rs:59–131,331–396`: schema permits missing code fields and null callout titles rejected by Serde. Verify provider support before adopting stricter variant schemas. | 6 |
| LR-013 | Confirmed | P2 | `state:595–598,1113–1167`, `views/recap_browser.rs:166–179`: first page only, 40 lectures before filtering, eight folders, 16 total hits. Preserve compact result limits after matching and ranking. | 7 |
| LR-014 | Confirmed | P2 | `state:323–352`, `views/reader/mod.rs:244–303`, `views/shell.rs:67–73`: guessed offsets and unconsumed targets. Use measured anchors, not another offset formula. | 7 |
| LR-015 | Partially confirmed | P3 | `views/reader/mod.rs:29–45,107–124,186–232`, `core/note/export.rs:42–52`: clones, parsing, highlighting, layout and reading-time summary repeat. Full Markdown export is already on demand. Frame impact unmeasured. | 9 |
| LR-016 | Confirmed | P2 | `core/generator.rs:219–260`, `core/transcription.rs:105–172`: kill-on-drop is not a deadline. Bound the complete stage, including fallback and pipe handling. | 4 |
| LR-017 | Partially confirmed | P3 | `core/transcription.rs:177–220`: bundled worker retains capacity after VAD. Raw samples are about 220 MiB/hour, not an RSS measurement or evidence of a leak. Profile before chunking. | 9 |
| LR-018 | Partially confirmed | P3 | `core/transcription.rs:48–99`, `state:699–706`: both cached models are hashed on blocking workers. Cost is unmeasured; metadata caching is not equivalent to content verification. | 9 |
| LR-019 | Partially confirmed | P2 | `auth-helper/main.rs:45–57,126–175`, `core/panopto.rs:549–560`, `state:535–568`: substring checks are weak, but cookies are requested for the configured home URL and `.ASPXAUTH` is required. Disclosure was not demonstrated. Validate origin before sending credentials. | 3 |
| LR-020 | Confirmed | P2 | Workspace tests miss storage failure paths and application workflows. Add focused regressions with each fix rather than a separate test-framework project. | 0–10 |
| LR-021 | Confirmed | P3 | `core/note/export.rs:104–181,210–219`: fixed delimiters and arrows lose semantics. Escape only in the relevant Markdown or Mermaid context. | 8 |
| LR-022 | Confirmed | P3 | `core/generator.rs:112–151,187–200`: early repair errors bypass cleanup. Keep a managed schema file alive through both attempts. It contains schema, not lecture text. | 4 |
| LR-023 | Confirmed | P3 | `core/panopto.rs:179–182,613–758`, `core/note/ast.rs:470,721–729`: reuse verification where useful; retain public caption functions pending a product decision. Wrapper removal is optional. | 3, 8 |
| LR-024 | Confirmed | P3 | `state:422–445`, `ui/theme.rs:269–305`: settings errors are ignored and detached fades can supersede newer settings. Invalidate old animation work on every theme application. | 8 |
| LR-025 | Confirmed | P3 | `README.md:30–45`, workspace manifests and `scripts/install-whisper`: native prerequisites and release checks are incomplete. No specific advisory or licensing violation was established. | 0, 10 |

### Additional issues to cover

| ID | Priority | Evidence and consequence | Batch |
|---|---|---|---|
| NEW-01 | P1 | `state:503–517`: helper sign-in announces success even when credential replacement fails. The previous account may return on restart. | 3 |
| NEW-02 | P2 | `views/reader/mod.rs:152–163`, `views/recap_browser.rs:34–49,252–299`: cached regeneration can run while signed out, but the only cancellation control is in authenticated ReCap. | 4 |
| NEW-03 | P2 | `core/storage.rs:91–110,388–403`, `views/recap_browser.rs:397–398,467–481`: session lookup and progress omit the tenant host. Collision frequency is unknown; test synthetic identical IDs across hosts. | 3, 5 |
| NEW-04 | P2 | `views/modals.rs:284–294`, `state:969–976`: selecting a module by display name can discard its code after a rename. Select existing modules by ID. | 2 |
| NEW-05 | P2 | `core/storage.rs:233–240`, `views/reader/mod.rs:152–163`: the sample's placeholder sentence enables a potentially paid regeneration. Exclude it unless a real transcript is available. | 5 |
| NEW-06 | P3 | `core/transcription.rs:22–45,105–125`: external Whisper receives title, module and glossary vocabulary in argv. Check private transport support without silently degrading transcription. | 6 |

## Implementation order

Start with **0 → 1**. Batch 4 can start after 0 in parallel with storage work. Batches 2 and 3 share the persistence safeguards from 1. Batch 5 requires safe replacement, module identity, job ownership and the host-key policy. Batch 6 can proceed after 4 without waiting for 5. Ship the partial-coverage warning and sample guard early if they can be isolated. Do not defer regression tests to the release batch.

| Batch | Deliverable | Depends on | Risk | Engineer-days |
|---|---|---|---|---:|
| 0 | Regression baseline | — | Low | 0.5–1.5 |
| 1 | Prevent destructive storage failures | 0 | Medium–high | 3–5 |
| 2 | Safe library operations and module identity | 1 | Medium | 2–4 |
| 3 | Authentication and session ownership | 1 | Medium | 2–4 |
| 4 | Job ownership, cancellation and process lifetime | 0; coordinate with 3 | Medium | 2–4 |
| 5 | Predictable regeneration | 1, 2, 4; host policy from 3 | Medium–high | 1.5–3 |
| 6 | Transcript privacy, coverage and schema | 4 | Medium | 2–5 |
| 7 | Search and reader navigation | 3 for pagination | Medium | 2–4 |
| 8 | Settings and export correctness | 1 | Low | 1–2 |
| 9 | Performance measurements | Stable representative workflows | Low for measurement | 1–2 |
| 10 | Release assurance | 0; final gate after functional fixes | Low | 1–2 |

**Planning allowance:** 18–36.5 engineer-days, roughly four to eight engineer-weeks for one engineer. Estimates exclude substantial optional performance changes and depend on live integration results.

## Batch 0 — Establish the regression baseline

**Review checkpoint.** The locked offline workspace suite passed all 38 default tests with eight ignored. Running the four storage regressions separately reproduced all four expected failures. The six screenshots match the documented dimensions. Batch 1 enabled all four regressions in the default suite.

Use disposable library fixtures, small failure-injection helpers, deterministic fake processes and sanitised responses. Capture the current reader, ReCap browser, settings and themes as visual references. Keep formatting-only changes separate from functional work.

**Tests and acceptance**

- [x] All 38 existing default tests pass; the four live or external tests remain opt-in.
- [x] Before fixes: disposable regressions reproduce LR-001, LR-002 and LR-003 without real credentials or user storage.
- [x] After fixes (Batch 1): remove each regression’s `#[ignore]` and verify it passes in the default suite.
- [x] Locked offline commands and visual checkpoints recorded below.

**Batch 0 results at `8180b64`.** No production code changed. [Storage regressions](crates/core/tests/storage_regressions.rs) use independent temporary roots and assert the desired safe outcomes. A file blocking directory creation reproduces loss of the original after a failed move (LR-001). Startup overwrites malformed bytes and reseeds after intentional deletion (LR-002, separate cases). Saving stale progress drops a newer note (LR-003). These tests do not exercise external processes or services; fake processes and sanitised responses belong with the workflows that use them.

| Check | Result |
|---|---|
| `cargo test --workspace --locked --offline` | Before and after: 38 passed, 0 failed. Ignored: 4 external before; 4 external plus 4 known storage failures after. |
| `cargo test --workspace --test storage_regressions --locked --offline -- --ignored` | All four failed at the expected safety assertions. Target only this suite, not all ignored workspace tests. |
| `cargo build --workspace --locked --offline` | Passed before and after. |
| `cargo check --workspace --all-targets --locked --offline` | Passed. |
| `cargo clippy --workspace --all-targets --locked --offline` | Completed with existing warnings; none in the new tests. |
| `cargo fmt --all -- --check` | Identical differences in 13 existing files before and after. The new test file passes standalone rustfmt. |

**Visual baseline.** Run the debug app under Xvfb with a fresh temporary HOME and XDG directories, default 14 px text, no session and the built-in Dijkstra note. At 1280×820 capture the [dark reader](docs/baseline/reader-dark.png), [Reader view](docs/baseline/focus-dark.png), then exit Reader view and select [All Lectures (signed out)](docs/baseline/recap-dark.png). Open [Settings](docs/baseline/settings-dark.png), save Sonora Light, reopen the [sample](docs/baseline/reader-light.png) and [resize to 900×720](docs/baseline/narrow-light.png). Compare after transitions settle. Authenticated browsing was not tested. No runtime performance comparison applies to this test-only batch.

## Batch 1 — Prevent destructive storage failures

Introduce explicit index load outcomes. Seed only when there is no prior library or note data. Block normal mutations on corrupt, unsupported or unreadable indexes. Preserve the damaged bytes and offer explicit recovery from a validated backup or note files; disclose metadata that cannot be reconstructed.

Use private same-directory temporary files, flush and sync as required for durable replacement, then publish atomically. Coordinate writers with a stable lock separate from the replaced index, or enforce one writable instance. Apply progress changes to the latest index under that ownership. Avoid blocking GPUI on a contended lock.

For a move, stage and publish the destination, commit the index, then clean up the original. Never remove a path that resolves to the replacement. Define restart recovery for interrupted multi-file operations and distinguish post-commit cleanup warnings from failed commits. Per-file rename alone is not a multi-file transaction.

Create app-owned private directories as `0700` and sensitive files, temporary replacements and backups as `0600`. Handle existing app-owned paths, including installations where the Whisper installer created the root. Do not follow unexpected symlinks or change unrelated XDG paths.

**Tests and acceptance**

- [x] Inject directory creation, destination write and index commit failures. After restart the original note is readable and the committed index is valid.
- [x] Interrupt each publication and cleanup boundary. Recovery yields the prior or new committed state, never a missing only copy or mismatched note/transcript pair.
- [x] Invalid, unreadable and unsupported indexes remain byte-for-byte unchanged across startup and attempted mutations. A missing index with existing notes offers recovery; a valid empty library stays empty.
- [x] Two stale snapshots cannot discard unrelated notes or progress. A second writer either coordinates or is explicitly denied writes.
- [x] Under permissive umasks, inspect modes at creation, before publication, and after replacement. No sensitive file is exposed before a later `chmod`.

**Stop condition:** no verified failure silently destroys the only usable note or replaces a damaged library with sample data.

### Batch 1 results against `671cf54`

**LR-001 and LR-003.** A nonblocking exclusive lock on the stable data directory covers library reads, recovery and mutations. The completion button requests the displayed action on a single key in the latest index. Two stale windows marking the same lecture read leave it read. Saves and moves write a private undo journal, publish the note and optional transcript, then atomically publish an index with a new revision. The next locked access restores the prior files if the index did not commit, or retries cleanup if it did. A committed cleanup failure leaves the new note readable, warns the user and pauses writes while cleanup remains pending. The reader loads a note and its transcript under one lock.

**LR-002.** Only a fresh store seeds the sample. Normal writes stop on missing indexes with existing data, invalid JSON, incompatible fields or read errors. Run `lectureright --recover-library` explicitly to rebuild from readable note files. It archives damaged bytes as `library.damaged-<uuid>` before replacement and refuses a valid index, pending journal, missing note collection or conflicting note copies. Progress, empty folders and original ordering cannot be reconstructed. A disposable CLI check recovered one note, preserved the damaged index at `0600` and refused a second rebuild.

**LR-004.** Private creation and migration cover the app data root, note and transcript directories, settings, session, index, journal and recovery copies. Same-directory replacements sync the file before rename and sync its parent afterwards. Tests cover permissive umask, staged files, legacy modes, an installer-created root, unchanged XDG parent and binary directory, and symlink refusal. The core crate now directly references the already locked libc version for no-follow file opens.

| Locked offline verification | Before | After |
|---|---|---|
| Workspace tests | 38 passed, 8 ignored. All four targeted storage regressions failed when enabled. | 64 passed, 4 external tests ignored, 0 failed |
| Workspace build and all-target check | Passed | Passed |
| Workspace all-target Clippy | Existing warnings | Passed with existing warnings |
| Workspace formatting | Differences in 13 files | Differences in 12 untouched files. All changed Rust files pass rustfmt. |
| Core tests under umask `000` | — | 49 passed, 4 external tests ignored |

**Recovery review.** Rollback stops before changing any files if the journal is incomplete or an in-place backup is missing, fails to parse as a study note or has the wrong note ID. First-launch checks ignore regular files matching the exact temporary filename format inside module and transcript directories. They leave those files in place. Regression tests cover both interrupted staging locations, similar filenames and symlinks.

[Transaction tests](crates/core/src/storage/transaction.rs) inject failures at destination write, journal, note and transcript publication, staged index commit, index publication, source cleanup, journal removal and rollback. [Storage regressions](crates/core/tests/storage_regressions.rs) also exercise blocked directories, same-path moves, failed cleanup, stale progress, lock contention, invalid indexes and explicit recovery. These are simulated interruptions with disposable storage. Physical power loss, live services and graphical interaction were not tested.

**Index publication review.** Progress, rename, recovery and deletion return the visible index with a warning if syncing its directory fails after publication. Deletion retains the note and transcript in that case because a crash could restore the previous index. Tests simulate the sync failure and compare each returned index with the one on disk.

**Local timing check.** Debug build, 50 sample copies in a disposable temporary directory, 41 warm iterations per operation. Median / p95 in milliseconds. Startup includes opening storage and loading the index. Progress includes reading the latest index in both runs. Moves alternate between two modules.

| Operation | Before | After |
|---|---|---|
| Storage startup | 0.692 / 0.709 | 1.107 / 1.127 |
| Progress | 2.136 / 2.185 | 2.194 / 2.226 |
| Move | 3.724 / 3.782 | 3.565 / 3.721 |

Startup now checks existing permissions. These measurements do not establish release performance or cold-disk latency.

**Review fixes.** Before rolling back a move, recovery reads the original note and verifies its ID. If that check fails, it leaves the destination, transcript and journal untouched for manual recovery. Module renames validate and stage every affected note, then journal the original bytes before replacing any note. A failed publication triggers immediate rollback. If interrupted, the next locked access resumes recovery using the index revision.

**Scope boundary.** Delete now publishes the index before file removal so failed publication cannot discard the source. Batch 2 still owns deletion confirmation, recoverable cleanup and error reporting, UI responsiveness and module identity. No later batch is marked complete.

## Batch 2 — Correct library mutations and module identity

**Status:** Next batch. Start from the verified Batch 1 storage safeguards and rerun the relevant baseline checks before implementation. The transactional rename regression already passes from Batch 1 review fixes. The remaining acceptance criteria below are open.

Confirm permanent deletion and stage it recoverably through index commit. Distinguish a missing optional transcript from an I/O failure. Avoid indefinite retention of deleted data or recovery that resurrects intentional deletions.

Resolve rename paths from the loaded summaries, validate files and stage changes before publishing. Run bulk I/O outside GPUI using existing runtime facilities and publish one current result. Avoid parallel file writes until needed. Preserve unique IDs, allocate unused suffixes for new slug collisions and offer non-destructive repair where existing IDs are ambiguous. Select existing modules by ID; normalise raw text only for new modules.

**Tests and acceptance**

- [ ] Cancel deletion, deny file removal, omit an optional transcript and fail index commit. Cancellation changes nothing; failures are accurately reported and committed data remains recoverable.
- [x] Rename modules of 1, 50 and 200 notes. Inject failures after the first, middle and last replacements. After recovery, index and document metadata agree.
- [ ] Instrument index reads: their count per rename is bounded independently of note count. During bulk I/O, the UI continues to process input; an old completion cannot replace newer state.
- [ ] Exercise `A+B`, `A B`, Unicode-only names, duplicate names and coded modules renamed without their code. Existing unique IDs remain stable, new distinct IDs do not collide, and selecting an existing module preserves its code.

## Batch 3 — Make authentication and sign-out deterministic

Validate canonical HTTPS origins before sending credentials. Reject user information and unexpected URL components, confirm custom tenants explicitly, allow intermediary SSO identity providers and require the expected origin only for completion. Reuse a successful lecture fetch for verification where appropriate; zero lectures is valid.

Treat stored credentials as pending verification. Give sign-in, refresh, diagnostics and authenticated downloads a session identity. Invalidate old work and clear session-specific lists, filters, search inputs and diagnostics on account change. Keep local notes usable offline. Distinguish expiry from network errors. On persistence failure, reject the account transition or present an explicit temporary state without silently restoring the previous account. On failed sign-out, invalidate in-memory access and disclose remaining disk credentials.

Define host-scoped remote keys and backward-compatible lookup using existing note sources. Do not guess the tenant for ambiguous legacy progress records, discard progress or partition the whole local library by account.

**Tests and acceptance**

- [ ] Test valid custom tenants, external SSO redirects, unrelated URLs containing the hostname, malformed origins and wrong-host helper output. No credentials are sent before origin approval.
- [ ] Test invalid cookies, zero lectures, expiry and transient failure. Success requires verification; transient failures preserve valid stored credentials.
- [ ] Complete refresh, sign-in, download and diagnostic callbacks after sign-out or account replacement. Old results cannot restore data or publish work for another session.
- [ ] Inject credential save and deletion failures, then restart. No false success or silent return to an unexpected account. No cookie values appear in diagnostics or errors.
- [ ] Identical synthetic session IDs on two hosts do not cross-select notes or progress; legacy records remain recoverable. Local notes remain readable while signed out.

## Batch 4 — Correct generation ownership and child-process lifetime

Use the existing job ID consistently for progress, errors, saves, route changes and final cleanup. Check ownership at the commit boundary, not only before a long save. Define when a job can no longer be cancelled. Carry cancellation through preparation, transcription, first AI invocation and repair; a borrowed receiver or outer cancellation boundary may suffice.

Use stage-appropriate deadlines covering pipes, execution and fallback attempts. Allow slow CPU transcription, but bound total retries. Terminate and reap children on failure or timeout. Retain a managed temporary schema through both attempts. Show a compact cancel control wherever an active job is visible, including signed-out cached regeneration.

**Tests and acceptance**

- [ ] Fake successful, malformed, repaired, failed and hung processes. Cancel during preparation, transcription, first generation and repair. Cancellation, timeout and ordinary failure produce distinct outcomes.
- [ ] Cancel A, start B, then complete A with success and failure. A cannot write, reroute, notify as current, clear B or disable B's cancellation.
- [ ] Hung children exit within the configured timeout plus a documented cleanup allowance. No schema files remain after normal exits, cancellation, errors or timeouts.
- [ ] GPU-to-CPU fallback still works. A signed-out user can cancel cached regeneration without authenticating.

## Batch 5 — Make regeneration predictable and non-destructive

Choose the canonical existing note deterministically for each host/session. The reader targets its selected note; ReCap and Quick Switcher resolve the correct remote identity. Preserve logical ID, completion, source and manual filing. Keep the prior note and transcript until the replacement is committed together. Detect deletion or a conflicting move while generation runs. Preserve existing duplicates unless the user chooses to remove them. Do not add version-history infrastructure.

Exclude the sample placeholder from regeneration unless a real source transcript exists.

**Tests and acceptance**

- [ ] Regenerate from the reader and ReCap. Note count and logical ID remain stable; ReCap opens the committed content. Manual module and completion state survive.
- [ ] Cancel or fail each save stage. The prior note and transcript remain intact after restart.
- [ ] Delete or move the target mid-job. No silent resurrection or reversal of a newer filing decision.
- [ ] Existing duplicates remain available with deterministic selection. No AI process starts for the built-in placeholder.

## Batch 6 — Protect transcript privacy and generation correctness

Disclose partial coverage at both current byte limits immediately. Keep the complete transcript available. Validate the installed `agy` protocol using non-sensitive fixtures before replacing transport: structured stdin changes the output envelope and may affect schema handling and repair. Do not silently fall back to exposing content in argv. Keep model context limits separate from process limits; defer multi-pass synthesis until actual lecture sizes justify it.

Require fields per generated block variant within the provider's supported schema subset. Validate fixtures against both JSON Schema and Serde without tightening the saved-note reader. Check private prompt transport for optional external Whisper; document unsupported limitations rather than silently losing vocabulary quality.

**Tests and acceptance**

- [ ] Test byte lengths just below, at and above 110,000 and 120,000, including multibyte boundaries and oversized repair output. Every application-imposed omission is disclosed; cached source text remains complete.
- [ ] Fake CLI process inspection finds no transcript or repair sentinel in AI arguments. Verify structured success, failure and repair envelopes, then confirm compatibility with a separately authorised real CLI check.
- [ ] Positive and negative fixtures cover every block variant, including missing code fields, null callout titles and malformed diagrams. Supported valid fixtures deserialize; known invalid cases fail before persistence. Existing saved notes still open.
- [ ] Record the external Whisper vocabulary transport decision and compare transcription quality before changing prompt behaviour.

## Batch 7 — Restore discoverability and accurate navigation

Search all cached lectures before ranking and limiting results. Keep the compact switcher, make commands reachable, add a module overflow selector and use explicit load-more after verifying Panopto pagination. Deduplicate pages and reject stale responses.

Resolve section targets after layout using measured positions or stable anchors. Consume each pending target once, only after a successful open. Deliberately reset or restore scroll per note. Account for font, width and glossary placement changes without replacing elastic scrolling.

**Tests and acceptance**

- [ ] With 200+ lectures and 12+ folders, unique matches beyond position 40 and folders beyond eight are reachable. A crowded query does not permanently hide commands or relevant lectures.
- [ ] Overlapping pages produce no duplicate rows. Additional pages are reachable; loading errors retain the current page and permit retry.
- [ ] Test uneven sections, glossary and self-check, resized windows, different font sizes, and normal/reader modes. Requested headings are visible subject to scroll bounds; unrelated renders do not jump back.
- [ ] Opening another note does not inherit unrelated scroll position. Failed opens cannot send a target to the previous document.

## Batch 8 — Correct settings and exports

Surface persistence failures while retaining live preview. Supersede outdated fades, including when switching to reduced motion or applying non-animated settings. Preserve the 320 ms crossfade and current interpolation.

Escape Markdown table cells, choose delimiters from literal content and preserve supported Mermaid labels, identifiers and edge styles. Avoid global escaping that damages mathematics or normal prose. Remove the single-use conversion wrapper opportunistically; keep caption APIs unless their removal is separately approved.

**Tests and acceptance**

- [ ] Ten rapid toggles settle on the last requested theme. Enabling reduced motion prevents all earlier animation tasks from changing it. Failed writes are visible; successful settings survive restart.
- [ ] Delimiter-heavy fixtures cover nested backticks, pipes, multiline cells, diagram labels and edge styles. Ordinary sample exports remain semantically unchanged.

## Batch 9 — Measure before optimising

Use repeated release-build runs on documented hardware and fixed fixtures. Record medians and high-percentile timings, not single debug runs. Separate OS cache effects from physical I/O.

| Workload | Measure | First option if justified |
|---|---|---|
| Large-library startup and rename | Latency, index reads, memory, UI responsiveness | Remove residual redundant reads before broader changes. |
| Rich notes and unrelated state updates | Frame times, clones, reading-time work, highlighting, math parsing and diagram layout | Compute reading time on content change; avoid unnecessary captures, then cache only measured hot paths. |
| 30/60/120-minute lectures | Peak RSS, backend, transcription time and quality | Test metadata-based reservation and selective capacity release before chunking. |
| Repeated model preparation | Hashing time and percentage of end-to-end duration | Keep SHA-256 verification unless a measured gain and an explicit integrity policy justify change. |
| Idle application | CPU time and wakeups | Investigate only recurring measured work. |

**Tests and acceptance**

- [ ] Record baseline and post-change distributions on the same hardware. Use 16.7 ms per frame as a 60 Hz reference, not a claimed existing result.
- [ ] Require repeatable improvement in the target workload without meaningful regression elsewhere. If no material bottleneck exists, close the task without modifying code.
- [ ] Verify cache invalidation after regeneration, theme, font and viewport changes. Bound cache memory. Do not cache stale content using note ID alone.
- [ ] Compare representative transcripts before and after allocation changes. No new omissions, boundary duplication or loss of fallback. Do not weaken content verification based only on timestamps or size.

## Batch 10 — Establish release safeguards

Document native GTK3, WebKitGTK, GPUI Linux backend, FFmpeg, Vulkan and build-tool prerequisites, supported `agy` capabilities, storage locations, recovery and authentication behaviour. Preserve the lockfile, pinned GPUI revision and pinned optional installer sources. Establish formatting separately from functional changes. Keep online advisory checks separate from offline development.

**Tests and acceptance**

- [ ] A clean supported Linux environment builds both executables using documented steps and `cargo build --workspace --locked`.
- [ ] After dependency provisioning, locked offline workspace tests pass without production credentials. Formatting passes after its dedicated baseline change; Clippy has a documented enforced baseline.
- [ ] Dependency advisory checks run and produce reviewable results. Font redistribution rights and required notices are documented before binary distribution.
- [ ] Separately authorised live SSO, pagination and AI protocol checks are recorded before claiming those integrations verified.

## Preservation and final release gate

Keep the existing GPUI/GTK helper isolation, Tokio runtime, native mathematics and diagrams, Syntect highlighting, shared note AST, cached transcript viewer, Markdown copy, GPU/CPU fallback, checksummed model downloads, managed temporary audio and signed media URLs outside FFmpeg argv. Preserve the current typography, theme interpolation, reduced motion, momentum and elastic scrolling. Compare representative dark/light, narrow/wide and reader-mode screens against Batch 0 references.

Do not introduce a database migration, framework replacement, general workflow engine, global identifier rewrite, automatic duplicate deletion, blanket animation removal, reader virtualisation or mandatory chunking to close these findings. Extract small helpers only where they eliminate divergent behaviour.

- [ ] Storage fault tests show no loss of the only usable note, no silent reseeding, no stale overwrites and private creation from the outset.
- [ ] Account changes and cancellation cannot publish stale results. Regeneration preserves the intended note, transcript, progress and filing on every failure path.
- [ ] AI transport protects transcript content and discloses application-imposed omissions. Search and measured navigation work on representative libraries.
- [ ] Visual comparisons and interaction checks preserve reading quality and accessibility settings. No known P1 remains open.
- [ ] Offline regressions, clean build and distribution checks pass. Record any unverified live or performance assumptions explicitly rather than claiming success.

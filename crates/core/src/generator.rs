//! Local Antigravity CLI (`agy`) runner for Hydrogen High study-note distillation.

use std::path::PathBuf;
use std::process::Stdio;

use serde_json::Value;
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::note::{
    CURRENT_SCHEMA_VERSION, GeneratedNotePayload, NoteSource, StudyNote, study_note_json_schema,
};

pub const DEFAULT_AGY_BINARY: &str = "agy";
pub const DEFAULT_MODEL: &str = "gemini-4-hydrogen-high";

#[derive(Clone, Debug)]
pub struct GenerationRequest {
    pub lecture_title: String,
    pub module_code: Option<String>,
    pub module_name: String,
    pub lecture_date: Option<String>,
    pub duration_minutes: Option<u32>,
    pub source: NoteSource,
    pub transcript_text: String,
}

#[derive(Debug, Error)]
pub enum GeneratorError {
    #[error("Antigravity CLI (`{binary}`) could not be started: {reason}")]
    SpawnFailed { binary: String, reason: String },
    #[error("Note generation was cancelled")]
    Cancelled,
    #[error("Antigravity CLI failed (exit {code:?}): {stderr}")]
    ProcessFailed { code: Option<i32>, stderr: String },
    #[error("Could not parse structured StudyNote JSON from agy output: {0}")]
    InvalidOutput(String),
}

/// Maximum byte length of the transcript embedded in the prompt so the full
/// `--print` argument stays safely below Linux's 128 KiB `MAX_ARG_STRLEN` limit.
const MAX_TRANSCRIPT_BYTES: usize = 110_000;

/// Maximum byte length of any prompt passed to `agy --print` (below 128 KiB `MAX_ARG_STRLEN`).
const MAX_ARGV_PROMPT_BYTES: usize = 120_000;

/// Build the anti-waffle, exam-complete distillation prompt passed to `agy --print`.
pub fn build_distillation_prompt(req: &GenerationRequest) -> String {
    let transcript = if req.transcript_text.len() > MAX_TRANSCRIPT_BYTES {
        let mut end = MAX_TRANSCRIPT_BYTES;
        while !req.transcript_text.is_char_boundary(end) {
            end -= 1;
        }
        format!(
            "{}\n\n[Transcript truncated at {MAX_TRANSCRIPT_BYTES} bytes for CLI argument limit]",
            &req.transcript_text[..end]
        )
    } else {
        req.transcript_text.clone()
    };

    format!(
        r#"You are LectureRight, an expert university STEM & Computer Science academic note-maker.
Distil the raw lecture transcript below into bite-sized, crystal-clear, yet 100% exam-complete study notes matching the provided JSON Schema.

STRICT QUALITY RULES:
1. REMOVE ALL WAFFLE: Cut anecdotes, greetings, microphone checks, assignment deadline admin, housekeeping, jokes, filler words, and verbal repetition.
2. PRESERVE 100% OF EXAMINABLE SUBSTANCE: Never drop a theorem, formula, complexity bound, proof intuition, edge case, algorithm step, definition, worked example, or distinction between concepts.
3. MAKE IT BITE-SIZED TO READ: Organize into clear numbered sections with short scannable paragraphs, structured lists, and visual blocks—never walls of text.
4. USE RICH BLOCK TYPES PROACTIVELY:
   - Use `math_block` (valid standard LaTeX: `\frac`, `\sum`, `\int`, `\sqrt`, `\mathbb`, `\mathcal`, `\begin{{bmatrix}}`, Greek symbols, super/subscripts) for every formula, recurrence, or derivation, paired with a crisp plain-English `explanation`.
   - Use `inline` `math` spans (`kind: "math"`) for mathematical variables/expressions inside prose.
   - Use `diagram` (`flowchart`, `architecture`, `concept_map`, or `state_machine` with 3-8 clear nodes and labelled edges) whenever the lecture explains a process, pipeline, algorithm loop, architecture, or state transition.
   - Use `code_block` whenever code, pseudocode, SQL, shell commands, or syntax examples appear.
   - Use `callout` blocks thoughtfully:
     * `you_should_know`: crucial invariants, subtle traps, or core exam insights
     * `exam_tip`: common exam questions, trace techniques, or mark-scheme expectations
     * `definition`: formal definitions
     * `warning`: common misconceptions or failure conditions
     * `info`: helpful synthesis or context
     * `example`: concise worked examples
   - Use `table` for comparisons/trade-offs/complexity summaries and `timeline` for ordered multi-step proofs or procedures.
   - Populate `tldr` (2-4 sharp sentences), `key_takeaways` (3-6 punchy bullets), `glossary` (key terms), and `self_check` (2-5 active-recall exam-style Q&A cards).
5. OUTPUT STRICT JSON ONLY matching the JSON Schema—no extra prose or markdown fences outside the JSON object.

LECTURE METADATA:
- Lecture Title: {title}
- Module: {module}
- Date: {date}

RAW LECTURE TRANSCRIPT:
---
{transcript}
---"#,
        title = req.lecture_title,
        module = req.module_name,
        date = req.lecture_date.as_deref().unwrap_or("Unknown"),
        transcript = transcript,
    )
}

/// Invoke the local `agy` CLI with Hydrogen High (`gemini-4-hydrogen-high`) and `--json-schema`.
pub async fn generate_study_note(
    agy_binary: &str,
    model: &str,
    request: &GenerationRequest,
    mut cancel_rx: Option<oneshot::Receiver<()>>,
) -> Result<StudyNote, GeneratorError> {
    let schema_path = write_temp_schema_file()?;
    let prompt = build_distillation_prompt(request);

    let first_attempt = run_agy_once(
        agy_binary,
        model,
        &schema_path,
        &prompt,
        &mut cancel_rx,
    )
    .await;

    let payload = match first_attempt {
        Ok(raw) => match parse_generated_payload(&raw) {
            Ok(p) => p,
            Err(first_err) => {
                // One automatic repair pass if the CLI returned malformed JSON.
                let repair_prompt = format!(
                    "The previous output could not be parsed as valid LectureRight StudyNote JSON ({first_err}).\n\
                     Repair it into a SINGLE valid JSON object strictly conforming to the JSON Schema with no extra text.\n\n\
                     PREVIOUS OUTPUT:\n{raw}"
                );
                let repaired = run_agy_once(
                    agy_binary,
                    model,
                    &schema_path,
                    &repair_prompt,
                    &mut cancel_rx,
                )
                .await?;
                parse_generated_payload(&repaired)?
            }
        },
        Err(e) => {
            let _ = std::fs::remove_file(&schema_path);
            return Err(e);
        }
    };

    let _ = std::fs::remove_file(&schema_path);

    let id = uuid::Uuid::new_v4().to_string();
    let title = if payload.title.trim().is_empty() {
        request.lecture_title.clone()
    } else {
        payload.title
    };
    let module_code = request.module_code.clone().or(payload.module_code);
    let module_name = if !request.module_name.trim().is_empty() {
        request.module_name.clone()
    } else {
        payload
            .module_name
            .unwrap_or_else(|| "General".to_string())
    };

    Ok(StudyNote {
        schema_version: CURRENT_SCHEMA_VERSION,
        id,
        title,
        module_code,
        module_name,
        lecture_date: request.lecture_date.clone(),
        duration_minutes: request.duration_minutes,
        source: request.source.clone(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        model: model.to_string(),
        tldr: payload.tldr,
        key_takeaways: payload.key_takeaways,
        sections: payload.sections,
        glossary: payload.glossary,
        self_check: payload.self_check,
    })
}

fn write_temp_schema_file() -> Result<PathBuf, GeneratorError> {
    let dir = std::env::temp_dir();
    let path = dir.join(format!(
        "lectureright-schema-{}.json",
        uuid::Uuid::new_v4()
    ));
    let schema = serde_json::to_string_pretty(&study_note_json_schema())
        .map_err(|e| GeneratorError::InvalidOutput(e.to_string()))?;
    std::fs::write(&path, schema).map_err(|e| GeneratorError::SpawnFailed {
        binary: "schema".to_string(),
        reason: e.to_string(),
    })?;
    Ok(path)
}

async fn run_agy_once(
    agy_binary: &str,
    model: &str,
    schema_path: &PathBuf,
    prompt: &str,
    cancel_rx: &mut Option<oneshot::Receiver<()>>,
) -> Result<String, GeneratorError> {
    let bounded_prompt = if prompt.len() > MAX_ARGV_PROMPT_BYTES {
        let mut end = MAX_ARGV_PROMPT_BYTES;
        while !prompt.is_char_boundary(end) {
            end -= 1;
        }
        &prompt[..end]
    } else {
        prompt
    };

    let mut cmd = Command::new(agy_binary);
    cmd.current_dir(std::env::temp_dir())
        .arg("--model")
        .arg(model)
        .arg("--disable-slash-commands")
        .arg("--output-format")
        .arg("json")
        .arg("--json-schema")
        .arg(schema_path)
        .arg("--print")
        .arg(bounded_prompt)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = cmd.spawn().map_err(|e| GeneratorError::SpawnFailed {
        binary: agy_binary.to_string(),
        reason: e.to_string(),
    })?;

    let output = if let Some(rx) = cancel_rx.take() {
        tokio::select! {
            res = child.wait_with_output() => {
                res.map_err(|e| GeneratorError::SpawnFailed {
                    binary: agy_binary.to_string(),
                    reason: e.to_string(),
                })?
            }
            _ = rx => {
                // `child` is dropped with `kill_on_drop(true)`
                return Err(GeneratorError::Cancelled);
            }
        }
    } else {
        child
            .wait_with_output()
            .await
            .map_err(|e| GeneratorError::SpawnFailed {
                binary: agy_binary.to_string(),
                reason: e.to_string(),
            })?
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(GeneratorError::ProcessFailed {
            code: output.status.code(),
            stderr: detail,
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Unwrap `agy --output-format json` envelope (or direct/fenced JSON) into `GeneratedNotePayload`.
pub fn parse_generated_payload(raw_stdout: &str) -> Result<GeneratedNotePayload, GeneratorError> {
    let trimmed = strip_code_fences(raw_stdout.trim());

    // 1. Direct deserialization if `raw_stdout` is already the note JSON.
    if let Ok(payload) = serde_json::from_str::<GeneratedNotePayload>(trimmed) {
        return Ok(payload);
    }

    // 2. Unwrap common CLI JSON envelopes (`result`, `response`, `output`, `text`, `content`, `structured_output`).
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        for key in [
            "structured_output",
            "result",
            "response",
            "output",
            "text",
            "content",
            "message",
        ] {
            if let Some(inner) = val.get(key) {
                if inner.is_object() {
                    if let Ok(payload) =
                        serde_json::from_value::<GeneratedNotePayload>(inner.clone())
                    {
                        return Ok(payload);
                    }
                } else if let Some(s) = inner.as_str() {
                    let clean = strip_code_fences(s.trim());
                    if let Ok(payload) = serde_json::from_str::<GeneratedNotePayload>(clean) {
                        return Ok(payload);
                    }
                    if let Some(slice) = extract_outermost_json_object(clean) {
                        if let Ok(payload) = serde_json::from_str::<GeneratedNotePayload>(slice) {
                            return Ok(payload);
                        }
                    }
                }
            }
        }
    }

    // 3. Fallback: find outermost `{ ... }` JSON object in mixed stdout.
    if let Some(slice) = extract_outermost_json_object(trimmed) {
        if let Ok(payload) = serde_json::from_str::<GeneratedNotePayload>(slice) {
            return Ok(payload);
        }
    }

    Err(GeneratorError::InvalidOutput(format!(
        "Failed to decode StudyNote JSON from output ({} chars)",
        raw_stdout.len()
    )))
}

fn strip_code_fences(s: &str) -> &str {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("```json") {
        rest.trim().trim_end_matches("```").trim()
    } else if let Some(rest) = s.strip_prefix("```") {
        rest.trim().trim_end_matches("```").trim()
    } else {
        s
    }
}

fn extract_outermost_json_object(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = s.rfind('}')?;
    if end > start {
        Some(&s[start..=end])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_direct_and_enveloped_agy_json() {
        let note_json = r#"{
            "title": "Binary Heaps",
            "tldr": "Heaps support O(log n) push and pop.",
            "key_takeaways": ["Complete binary tree"],
            "sections": [],
            "glossary": [],
            "self_check": []
        }"#;
        let direct = parse_generated_payload(note_json).unwrap();
        assert_eq!(direct.title, "Binary Heaps");

        let wrapped = serde_json::json!({
            "type": "result",
            "result": format!("```json\n{note_json}\n```")
        })
        .to_string();
        let unwrapped = parse_generated_payload(&wrapped).unwrap();
        assert_eq!(unwrapped.title, "Binary Heaps");
    }

    #[tokio::test]
    #[ignore = "invokes local agy CLI with network access"]
    async fn smoke_test_real_agy_hydrogen_high() {
        let req = GenerationRequest {
            lecture_title: "Binary Search Trees".into(),
            module_code: Some("CSC2032".into()),
            module_name: "CSC2032 — Algorithm Design".into(),
            lecture_date: Some("2026-10-20".into()),
            duration_minutes: Some(50),
            source: NoteSource::LocalImport {
                filename: "smoke.txt".into(),
            },
            transcript_text: "Good morning everyone, can you hear me at the back? Great. \
                Remember coursework is due Friday. Okay, today we study Binary Search Trees. \
                The BST invariant states that for every node x, all keys in x.left are strictly \
                less than x.key and all keys in x.right are greater than or equal to x.key. \
                Search, insert, and delete run in O(h) time where h is the height of the tree: \
                O(log n) when balanced, O(n) worst case on sorted input."
                .into(),
        };
        let note = generate_study_note(DEFAULT_AGY_BINARY, DEFAULT_MODEL, &req, None)
            .await
            .expect("agy Hydrogen High generation should succeed");
        assert!(!note.title.is_empty());
        assert!(!note.tldr.is_empty());
        assert!(!note.sections.is_empty());
        assert_eq!(note.model, DEFAULT_MODEL);
        let combined = format!("{} {}", note.title, note.tldr).to_lowercase();
        assert!(
            combined.contains("binary search tree") || combined.contains("bst"),
            "generated note should reflect the transcript, got: {combined}"
        );
    }
}

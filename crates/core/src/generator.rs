//! Local CLI agent runners for structured study-note distillation.

use std::{path::Path, time::Duration};

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::agents::{AgentKind, LocalAgent, codex_model_and_effort};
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
    #[error("CLI agent (`{binary}`) could not be started: {reason}")]
    SpawnFailed { binary: String, reason: String },
    #[error("Note generation was cancelled")]
    Cancelled,
    #[error("Note generation timed out, including any repair attempt")]
    Timeout,
    #[error("The response exceeded the 120,000-byte repair limit. No partial repair was saved.")]
    RepairTooLarge,
    #[error("CLI agent failed (exit {code:?}): {stderr}")]
    ProcessFailed { code: Option<i32>, stderr: String },
    #[error("Could not parse structured StudyNote JSON from agent output: {0}")]
    InvalidOutput(String),
}

// Content budgets are independent of the transport. Keep the full source on disk.
const MAX_TRANSCRIPT_BYTES: usize = 110_000;
const MAX_PROMPT_BYTES: usize = 120_000;
const GENERATION_TIMEOUT: Duration = Duration::from_secs(15 * 60);
fn prefix(text: &str, limit: usize) -> &str {
    &text[..text.floor_char_boundary(limit.min(text.len()))]
}

pub fn build_distillation_prompt(req: &GenerationRequest) -> String {
    prompt_with_source_offset(req).0
}

fn prompt_with_source_offset(req: &GenerationRequest) -> (String, usize) {
    let mut prompt = format!(
        r#"You are LectureRight, an expert university STEM & Computer Science academic note-maker.
Distil the raw lecture transcript below into bite-sized, crystal-clear, accurate study notes covering the supplied excerpt matching the provided JSON Schema.

STRICT QUALITY RULES:
1. REMOVE ALL WAFFLE: Cut anecdotes, greetings, microphone checks, assignment deadline admin, housekeeping, jokes, filler words, and verbal repetition.
2. PRESERVE 100% OF EXAMINABLE SUBSTANCE: Never drop a theorem, formula, complexity bound, proof intuition, edge case, algorithm step, definition, worked example, or distinction between concepts.
3. MAKE IT BITE-SIZED TO READ: Organize into clear numbered sections with short scannable paragraphs, structured lists, and visual blocks—never walls of text.
4. USE RICH BLOCK TYPES PROACTIVELY:
   - Use `math_block` (valid standard LaTeX: `\frac`, `\sum`, `\int`, `\sqrt`, `\mathbb`, `\mathcal`, `\begin{{bmatrix}}`, Greek symbols, super/subscripts) for every formula, recurrence, or derivation, paired with a crisp plain-English `explanation`.
   - Use `inline` `math` spans (`kind: "math"`) for mathematical variables/expressions inside prose.
   - Use `diagram` (set `kind` to `flowchart`, `architecture`, `concept_map`, or `state_machine` with 3-8 clear nodes and labelled edges) whenever the lecture explains a process, pipeline, algorithm loop, architecture, or state transition.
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
5. Correct obvious speech recognition errors using the surrounding explanation and module context. Preserve negations, numbers and technical distinctions. Flag unresolved ambiguity instead of inventing missing facts.
6. OUTPUT STRICT JSON ONLY matching the JSON Schema—no extra prose or markdown fences outside the JSON object.

LECTURE METADATA:
- Lecture Title: {title}
- Module: {module}
- Date: {date}

RAW LECTURE TRANSCRIPT:
---
"#,
        title = req.lecture_title,
        module = req.module_name,
        date = req.lecture_date.as_deref().unwrap_or("Unknown"),
    );
    let offset = prompt.len();
    prompt.push_str(prefix(&req.transcript_text, MAX_TRANSCRIPT_BYTES));
    prompt.push_str("\n---");
    (prompt, offset)
}

/// Invoke the local `agy` CLI with Hydrogen High (`gemini-4-hydrogen-high`) and `--json-schema`.
pub async fn generate_study_note(
    agy_binary: &str,
    model: &str,
    request: &GenerationRequest,
    cancel_rx: Option<oneshot::Receiver<()>>,
) -> Result<StudyNote, GeneratorError> {
    generate_with_agent(
        &LocalAgent {
            kind: AgentKind::Antigravity,
            binary: agy_binary.into(),
        },
        model,
        request,
        cancel_rx,
    )
    .await
}

pub async fn generate_with_agent(
    agent: &LocalAgent,
    model: &str,
    request: &GenerationRequest,
    cancel_rx: Option<oneshot::Receiver<()>>,
) -> Result<StudyNote, GeneratorError> {
    generate_with_timeout(agent, model, request, cancel_rx, GENERATION_TIMEOUT).await
}

async fn generate_with_timeout(
    agent: &LocalAgent,
    model: &str,
    request: &GenerationRequest,
    mut cancel_rx: Option<oneshot::Receiver<()>>,
    limit: Duration,
) -> Result<StudyNote, GeneratorError> {
    let work = tokio::time::timeout(limit, generate(agent, model, request));
    let result = if let Some(ref mut rx) = cancel_rx {
        tokio::select! {biased;
            _=rx=>return Err(GeneratorError::Cancelled),
            result=work=>result
        }
    } else {
        work.await
    };
    result.map_err(|_| GeneratorError::Timeout)?
}

async fn generate(
    agent: &LocalAgent,
    model: &str,
    request: &GenerationRequest,
) -> Result<StudyNote, GeneratorError> {
    let schema = tempfile::Builder::new()
        .prefix("lectureright-schema-")
        .suffix(".json")
        .tempfile()
        .map_err(|e| GeneratorError::SpawnFailed {
            binary: "schema".into(),
            reason: e.to_string(),
        })?;
    let mut spec = study_note_json_schema();
    if agent.kind == AgentKind::Codex {
        require_all_properties(&mut spec);
    }
    serde_json::to_writer(schema.as_file(), &spec)
        .map_err(|e| GeneratorError::InvalidOutput(e.to_string()))?;
    // Agents without native structured output receive the schema within the stdin budget.
    let schema_prompt = match agent.kind {
        AgentKind::Gemini | AgentKind::Pi | AgentKind::OpenCode => {
            format!("Return one JSON object matching this JSON Schema:\n{spec}\n\n")
        }
        _ => String::new(),
    };
    let prompt_budget = MAX_PROMPT_BYTES - schema_prompt.len();
    let (full, metadata_len) = prompt_with_source_offset(request);
    let prompt = prefix(&full, prompt_budget);
    let partial_coverage =
        request.transcript_text.len() > MAX_TRANSCRIPT_BYTES || prompt.len() != full.len();
    if prompt.len() <= metadata_len || request.transcript_text.trim().is_empty() {
        return Err(GeneratorError::InvalidOutput(
            "No transcript text fits within the 120,000-byte prompt limit. Nothing was submitted."
                .into(),
        ));
    }
    let raw = run_agent_once(
        agent,
        model,
        schema.path(),
        &format!("{schema_prompt}{prompt}"),
    )
    .await?;
    let payload = match checked_payload(&raw) {
        Ok(p) => p,
        Err(_) => {
            let repair = format!(
                "Repair this previous response into a single valid StudyNote JSON object matching the schema. Return only JSON.\nPREVIOUS OUTPUT:\n{raw}"
            );
            if repair.len() > prompt_budget {
                return Err(GeneratorError::RepairTooLarge);
            }
            let repaired = run_agent_once(
                agent,
                model,
                schema.path(),
                &format!("{schema_prompt}{repair}"),
            )
            .await?;
            checked_payload(&repaired)?
        }
    };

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
        payload.module_name.unwrap_or_else(|| "General".to_string())
    };

    Ok(StudyNote {
        schema_version: CURRENT_SCHEMA_VERSION,
        partial_coverage,
        id,
        title,
        module_code,
        module_name,
        lecture_date: request.lecture_date.clone(),
        duration_minutes: request.duration_minutes,
        source: request.source.clone(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        model: if model.is_empty() {
            format!("{} (CLI default)", agent.kind.label())
        } else {
            model.to_owned()
        },
        tldr: payload.tldr,
        key_takeaways: payload.key_takeaways,
        sections: payload.sections,
        glossary: payload.glossary,
        self_check: payload.self_check,
    })
}

fn checked_payload(raw: &str) -> Result<GeneratedNotePayload, GeneratorError> {
    use crate::note::NoteBlock;
    // The stream wrapper has already been removed. Enforce the provider's
    // required fields here without changing Serde defaults for saved notes.
    let clean = strip_code_fences(raw.trim());
    let value: Value = serde_json::from_str(clean)
        .map_err(|_| GeneratorError::InvalidOutput("Expected a JSON note".into()))?;
    for field in ["key_takeaways", "glossary", "self_check"] {
        if !value[field].is_array() {
            return Err(GeneratorError::InvalidOutput(format!("Missing {field}")));
        }
    }
    for section in value["sections"].as_array().into_iter().flatten() {
        let blocks = section["blocks"]
            .as_array()
            .ok_or_else(|| GeneratorError::InvalidOutput("Missing section blocks".into()))?;
        if blocks
            .iter()
            .any(|block| block["type"] == "diagram" && !block["kind"].is_string())
        {
            return Err(GeneratorError::InvalidOutput("Missing diagram kind".into()));
        }
    }
    let note: GeneratedNotePayload = serde_json::from_value(value)
        .map_err(|_| GeneratorError::InvalidOutput("Invalid section or block fields".into()))?;
    let mut sections = std::collections::HashSet::new();
    for section in &note.sections {
        if section.id.is_empty() || !sections.insert(&section.id) {
            return Err(GeneratorError::InvalidOutput(
                "Missing or duplicate section ID".into(),
            ));
        }
        for block in &section.blocks {
            if let NoteBlock::Diagram { nodes, edges, .. } = block {
                let ids: std::collections::HashSet<_> =
                    nodes.iter().map(|n| n.id.as_str()).collect();
                if ids.is_empty()
                    || ids.contains("")
                    || ids.len() != nodes.len()
                    || edges
                        .iter()
                        .any(|e| !ids.contains(e.from.as_str()) || !ids.contains(e.to.as_str()))
                {
                    return Err(GeneratorError::InvalidOutput(
                        "Invalid diagram nodes or edges".into(),
                    ));
                }
            }
        }
    }
    Ok(note)
}

// Codex structured output requires every declared object property to be required.
// The existing schema already describes valid values for the optional fields.
fn require_all_properties(schema: &mut Value) {
    match schema {
        Value::Object(obj) => {
            if let Some(properties) = obj.get("properties").and_then(Value::as_object) {
                let required: Vec<_> = properties.keys().cloned().collect();
                obj.insert("required".into(), serde_json::json!(required));
            }
            for value in obj.values_mut() {
                require_all_properties(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(require_all_properties),
        _ => {}
    }
}

async fn run_agent_once(
    agent: &LocalAgent,
    model: &str,
    schema: &Path,
    prompt: &str,
) -> Result<String, GeneratorError> {
    if agent.kind == AgentKind::Antigravity {
        return run_agy_once(&agent.binary, model, schema, prompt).await;
    }
    let spawn_error = |e: std::io::Error| GeneratorError::SpawnFailed {
        binary: agent.binary.clone(),
        reason: e.to_string(),
    };
    let work_dir = tempfile::tempdir().map_err(spawn_error)?;
    let mut cmd = Command::new(&agent.binary);
    cmd.current_dir(work_dir.path()).env("NO_COLOR", "1");
    match agent.kind {
        AgentKind::Codex => {
            cmd.args([
                "--ask-for-approval",
                "never",
                "exec",
                "--sandbox",
                "read-only",
                "--skip-git-repo-check",
                "--ephemeral",
                "--json",
                "--output-schema",
            ])
            .arg(schema);
        }
        AgentKind::Claude => {
            let schema = std::fs::read_to_string(schema).map_err(spawn_error)?;
            cmd.args([
                "--print",
                "--output-format",
                "json",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--json-schema",
                &schema,
            ]);
        }
        AgentKind::Gemini => {
            cmd.args(["--output-format", "json", "--approval-mode", "plan"]);
        }
        AgentKind::Pi => {
            cmd.args([
                "--print",
                "--no-session",
                "--no-tools",
                "--no-extensions",
                "--no-skills",
                "--no-prompt-templates",
                "--no-context-files",
            ]);
        }
        AgentKind::OpenCode => {
            cmd.args(["run", "--format", "json"])
                .env("OPENCODE_CONFIG_CONTENT", r#"{"permission":{"*":"deny"}}"#);
        }
        AgentKind::Antigravity => unreachable!(),
    }
    let (model, effort) = if agent.kind == AgentKind::Codex {
        codex_model_and_effort(model)
    } else {
        (model, None)
    };
    if !model.is_empty() {
        cmd.args(["--model", model]);
    }
    if let Some(effort) = effort {
        cmd.arg("--config")
            .arg(format!("model_reasoning_effort={effort}"));
    }
    match agent.kind {
        AgentKind::Codex => {
            cmd.arg("-");
        }
        AgentKind::Gemini => {
            cmd.args(["--prompt", "Produce the requested study note as JSON."]);
        }
        AgentKind::OpenCode => {
            cmd.arg("Produce the requested study note as JSON.");
        }
        _ => {}
    }
    let (status, out) = crate::process::run(&mut cmd, prompt.as_bytes(), true)
        .await
        .map_err(spawn_error)?;
    if !status.success() {
        return Err(GeneratorError::ProcessFailed {
            code: status.code(),
            stderr: format!(
                "Check {} sign-in, model availability and CLI version.",
                agent.kind.label()
            ),
        });
    }
    agent_result(agent.kind, &out)
}

fn agent_result(kind: AgentKind, out: &[u8]) -> Result<String, GeneratorError> {
    let invalid =
        || GeneratorError::InvalidOutput(format!("Missing final {} response", kind.label()));
    let failed = || GeneratorError::ProcessFailed {
        code: None,
        stderr: format!("The {} turn did not succeed.", kind.label()),
    };
    match kind {
        AgentKind::Antigravity => final_result(out),
        AgentKind::Pi => String::from_utf8(out.to_vec()).map_err(|_| invalid()),
        AgentKind::Claude | AgentKind::Gemini => {
            let value: Value = serde_json::from_slice(out).map_err(|_| invalid())?;
            if value["is_error"] == true || !value["error"].is_null() {
                return Err(failed());
            }
            if let Some(output) = value["structured_output"].as_object() {
                return Ok(Value::Object(output.clone()).to_string());
            }
            value[if kind == AgentKind::Claude {
                "result"
            } else {
                "response"
            }]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(invalid)
        }
        AgentKind::Codex | AgentKind::OpenCode => {
            let mut result = String::new();
            let mut completed = false;
            for line in out
                .split(|&b| b == b'\n')
                .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
            {
                let event: Value = serde_json::from_slice(line).map_err(|_| invalid())?;
                match event["type"].as_str() {
                    Some("error" | "turn.failed") => return Err(failed()),
                    Some("item.completed")
                        if kind == AgentKind::Codex && event["item"]["type"] == "agent_message" =>
                    {
                        result = event["item"]["text"]
                            .as_str()
                            .ok_or_else(invalid)?
                            .to_owned();
                    }
                    Some("turn.completed") if kind == AgentKind::Codex => completed = true,
                    Some("text") if kind == AgentKind::OpenCode => {
                        result.push_str(event["part"]["text"].as_str().ok_or_else(invalid)?);
                    }
                    _ => {}
                }
            }
            if result.trim().is_empty() || (kind == AgentKind::Codex && !completed) {
                return Err(invalid());
            }
            Ok(result)
        }
    }
}

async fn run_agy_once(
    binary: &str,
    model: &str,
    schema: &Path,
    prompt: &str,
) -> Result<String, GeneratorError> {
    let mut cmd = Command::new(binary);
    cmd.current_dir(std::env::temp_dir());
    if !model.is_empty() {
        cmd.args(["--model", model]);
    }
    cmd.args([
        "--disable-slash-commands",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--json-schema",
    ])
    .arg(schema);
    let mut input = serde_json::json!({"event":"user","message":{"content":prompt}}).to_string();
    input.push('\n');
    let (status, out) = crate::process::run(&mut cmd, input.as_bytes(), true)
        .await
        .map_err(|e| GeneratorError::SpawnFailed {
            binary: binary.into(),
            reason: e.to_string(),
        })?;
    // Never log stderr, trace events or an echoed input from a failed turn.
    if !status.success() {
        return Err(GeneratorError::ProcessFailed {
            code: status.code(),
            stderr: "Check agy sign-in and stream-json support.".into(),
        });
    }
    final_result(&out)
}

fn final_result(out: &[u8]) -> Result<String, GeneratorError> {
    let mut result = None;
    for line in out
        .split(|&b| b == b'\n')
        .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
    {
        let event: Value = serde_json::from_slice(line)
            .map_err(|_| GeneratorError::InvalidOutput("Expected agy stream-json events".into()))?;
        if event["event"] == "error"
            || event["event"] == "result" && event["result"]["status"] != "SUCCESS"
        {
            return Err(GeneratorError::ProcessFailed {
                code: None,
                stderr: "The agy turn did not succeed.".into(),
            });
        }
        if event["event"] == "result" {
            if result.is_some() {
                return Err(GeneratorError::InvalidOutput("Multiple agy results".into()));
            }
            let r = &event["result"];
            let payload = if !r["structured_output"].is_null() {
                &r["structured_output"]
            } else {
                &r["response"]
            };
            result = Some(match payload {
                Value::String(text) => text.clone(),
                Value::Object(_) => payload.to_string(),
                _ => return Err(GeneratorError::InvalidOutput("Missing agy response".into())),
            });
        }
    }
    result.ok_or_else(|| GeneratorError::InvalidOutput("Missing final agy result".into()))
}

/// Unwrap `agy --output-format json` envelope (or direct/fenced JSON) into `GeneratedNotePayload`.
pub fn parse_generated_payload(raw_stdout: &str) -> Result<GeneratedNotePayload, GeneratorError> {
    let trimmed = strip_code_fences(raw_stdout.trim());

    let json = extract_outermost_json_object(trimmed).unwrap_or(trimmed);
    let direct_error = match serde_json::from_str::<GeneratedNotePayload>(json) {
        Ok(payload) => return Ok(payload),
        Err(err) => err,
    };

    // Prefer the structured note's error over errors from the CLI wrapper or its text copy.
    let mut inner_error = None;
    if let Ok(val) = serde_json::from_str::<Value>(json) {
        for key in [
            "structured_output",
            "result",
            "response",
            "output",
            "text",
            "content",
            "message",
        ] {
            let result = match val.get(key) {
                Some(inner @ Value::Object(_)) => GeneratedNotePayload::deserialize(inner),
                Some(Value::String(s)) => {
                    let clean = strip_code_fences(s.trim());
                    serde_json::from_str(extract_outermost_json_object(clean).unwrap_or(clean))
                }
                _ => continue,
            };
            match result {
                Ok(payload) => return Ok(payload),
                Err(err) => {
                    inner_error.get_or_insert_with(|| format!("{key}: {err}"));
                }
            }
        }
    }

    Err(GeneratorError::InvalidOutput(
        inner_error.unwrap_or_else(|| direct_error.to_string()),
    ))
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

    #[tokio::test]
    async fn timeout_is_distinct_and_cleans_up_schema() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("hung");
        let marker = dir.path().join("schema");
        std::fs::write(&exe,format!("#!/bin/sh\nfor arg; do last=$arg; done\nprintf %s \"$last\" > '{}'\nexec sleep 60\n",marker.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let request = GenerationRequest {
            lecture_title: "Test".into(),
            module_code: None,
            module_name: "Test".into(),
            lecture_date: None,
            duration_minutes: None,
            source: NoteSource::Sample,
            transcript_text: "fixture".into(),
        };
        let result = generate_with_timeout(
            &LocalAgent {
                kind: AgentKind::Antigravity,
                binary: exe.to_str().unwrap().into(),
            },
            "fixture",
            &request,
            None,
            Duration::from_millis(500),
        )
        .await;
        assert!(matches!(result, Err(GeneratorError::Timeout)));
        let path = std::fs::read_to_string(marker).unwrap();
        assert!(path.ends_with(".json") && !Path::new(&path).exists());
    }

    #[test]
    fn rejects_broken_diagram_references_before_persistence() {
        let mut note = serde_json::json!({"title":"Test","key_takeaways":[],"tldr":"x","glossary":[],"self_check":[],"sections":[{"id":"s","heading":"Flow","blocks":[{"type":"diagram","kind":"flowchart","nodes":[{"id":"a","label":"A"}],"edges":[{"from":"a","to":"missing"}]}]}]});
        assert!(checked_payload(&note.to_string()).is_err());
        note["sections"][0]["blocks"][0]["edges"][0]["to"] = "a".into();
        assert!(checked_payload(&note.to_string()).is_ok());
        note["sections"][0]["blocks"][0]
            .as_object_mut()
            .unwrap()
            .remove("kind");
        assert!(checked_payload(&note.to_string()).is_err());
    }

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

    #[test]
    fn missing_diagram_kind_defaults_but_invalid_kinds_report_the_inner_error() {
        use crate::note::{DiagramKind, NoteBlock};

        let mut wrapper = serde_json::json!({
            "structured_output": {
                "title": "Processes", "tldr": "Steps",
                "sections": [{"id": "a", "heading": "Flow", "blocks": [
                    {"type": "diagram", "nodes": []}
                ]}]
            },
            "response": "unusable fallback"
        });
        let note = parse_generated_payload(&wrapper.to_string()).unwrap();
        assert!(matches!(
            note.sections[0].blocks[0],
            NoteBlock::Diagram {
                kind: DiagramKind::Flowchart,
                ..
            }
        ));

        wrapper["structured_output"]["sections"][0]["blocks"][0]["kind"] = "unknown".into();
        let err = parse_generated_payload(&wrapper.to_string()).unwrap_err();
        assert!(
            err.to_string()
                .contains("structured_output: unknown variant"),
            "{err}"
        );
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

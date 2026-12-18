use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StudyNote {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial_coverage: bool,
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub module_code: Option<String>,
    pub module_name: String,
    #[serde(default)]
    pub lecture_date: Option<String>,
    #[serde(default)]
    pub duration_minutes: Option<u32>,
    #[serde(default)]
    pub source: NoteSource,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub model: String,
    pub tldr: String,
    #[serde(default)]
    pub key_takeaways: Vec<String>,
    #[serde(default)]
    pub sections: Vec<NoteSection>,
    #[serde(default)]
    pub glossary: Vec<GlossaryTerm>,
    #[serde(default)]
    pub self_check: Vec<CheckQuestion>,
}

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NoteSource {
    Panopto {
        host: String,
        session_id: String,
        #[serde(default)]
        folder_id: Option<String>,
        #[serde(default)]
        viewer_url: Option<String>,
    },
    LocalImport {
        filename: String,
    },
    #[default]
    Sample,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NoteSection {
    pub id: String,
    pub heading: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub blocks: Vec<NoteBlock>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NoteBlock {
    Heading {
        level: u8,
        #[serde(default)]
        id: String,
        text: String,
    },
    Paragraph {
        spans: Vec<InlineSpan>,
    },
    BulletList {
        #[serde(default)]
        ordered: bool,
        items: Vec<ListItem>,
    },
    Callout {
        kind: CalloutKind,
        title: String,
        #[serde(default)]
        body: Vec<InlineSpan>,
        #[serde(default)]
        bullets: Vec<Vec<InlineSpan>>,
    },
    CodeBlock {
        language: String,
        #[serde(default)]
        caption: Option<String>,
        code: String,
    },
    MathBlock {
        latex: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        explanation: Option<String>,
    },
    Diagram {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        kind: DiagramKind,
        #[serde(default)]
        direction: FlowDirection,
        nodes: Vec<DiagramNode>,
        #[serde(default)]
        edges: Vec<DiagramEdge>,
    },
    Table {
        #[serde(default)]
        caption: Option<String>,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Timeline {
        #[serde(default)]
        title: Option<String>,
        steps: Vec<TimelineStep>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ListItem {
    pub spans: Vec<InlineSpan>,
    #[serde(default)]
    pub children: Vec<ListItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Math(String),
    Highlight(String),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CalloutKind {
    Info,
    YouShouldKnow,
    ExamTip,
    Warning,
    Definition,
    Example,
}

impl CalloutKind {
    pub fn badge_label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::YouShouldKnow => "YOU SHOULD KNOW",
            Self::ExamTip => "EXAM TIP",
            Self::Warning => "WARNING",
            Self::Definition => "DEFINITION",
            Self::Example => "EXAMPLE",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiagramKind {
    #[default]
    Flowchart,
    Architecture,
    ConceptMap,
    StateMachine,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FlowDirection {
    #[default]
    TopDown,
    LeftRight,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeShape {
    #[default]
    Process,
    Decision,
    StartEnd,
    Data,
    Highlight,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagramNode {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub sublabel: Option<String>,
    #[serde(default)]
    pub shape: NodeShape,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EdgeStyle {
    #[default]
    Solid,
    Dashed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagramEdge {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub style: EdgeStyle,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimelineStep {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GlossaryTerm {
    pub term: String,
    pub definition: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckQuestion {
    pub question: String,
    pub answer: String,
}

/// Payload expected directly from the AI model (`agy --json-schema`), which is then
/// enriched with local metadata (id, source, generated_at, model) into a full `StudyNote`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GeneratedNotePayload {
    pub title: String,
    #[serde(default)]
    pub module_code: Option<String>,
    #[serde(default)]
    pub module_name: Option<String>,
    pub tldr: String,
    #[serde(default)]
    pub key_takeaways: Vec<String>,
    pub sections: Vec<NoteSection>,
    #[serde(default)]
    pub glossary: Vec<GlossaryTerm>,
    #[serde(default)]
    pub self_check: Vec<CheckQuestion>,
}

/// Strict Draft-07 JSON Schema passed to `agy --json-schema` for structured note output.
pub fn study_note_json_schema() -> Value {
    let inline_span_schema = json!({
        "type": "object",
        "required": ["kind", "value"],
        "properties": {
            "kind": {
                "type": "string",
                "enum": ["text", "bold", "italic", "code", "math", "highlight"]
            },
            "value": { "type": "string" }
        },
        "additionalProperties": false
    });

    let list_item_schema = json!({
        "type": "object",
        "required": ["spans"],
        "properties": {
            "spans": { "type": "array", "items": inline_span_schema },
            "children": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["spans"],
                    "properties": {
                        "spans": { "type": "array", "items": inline_span_schema }
                    },
                    "additionalProperties": false
                }
            }
        },
        "additionalProperties": false
    });

    let diagram_node_schema = json!({
        "type": "object",
        "required": ["id", "label"],
        "properties": {
            "id": { "type": "string" },
            "label": { "type": "string" },
            "sublabel": { "type": ["string", "null"] },
            "shape": {
                "type": "string",
                "enum": ["process", "decision", "start_end", "data", "highlight"]
            }
        },
        "additionalProperties": false
    });

    let diagram_edge_schema = json!({
        "type": "object",
        "required": ["from", "to"],
        "properties": {
            "from": { "type": "string" },
            "to": { "type": "string" },
            "label": { "type": ["string", "null"] },
            "style": { "type": "string", "enum": ["solid", "dashed"] }
        },
        "additionalProperties": false
    });

    let fields = json!({
        "level": { "type": "integer", "minimum": 2, "maximum": 3 },
        "id": { "type": "string" },
        "text": { "type": "string" },
        "spans": { "type": "array", "items": inline_span_schema },
        "ordered": { "type": "boolean" },
        "items": { "type": "array", "items": list_item_schema },
        "kind": { "type": "string" },
        "title": { "type": ["string", "null"] },
        "body": { "type": "array", "items": inline_span_schema },
        "bullets": {
            "type": "array",
            "items": { "type": "array", "items": inline_span_schema }
        },
        "language": { "type": "string" },
        "caption": { "type": ["string", "null"] },
        "code": { "type": "string" },
        "latex": { "type": "string" },
        "label": { "type": ["string", "null"] },
        "explanation": { "type": ["string", "null"] },
        "direction": { "type": "string", "enum": ["top_down", "left_right"] },
        "nodes": { "type": "array", "minItems":1,"items": diagram_node_schema },
        "edges": { "type": "array", "items": diagram_edge_schema },
        "headers": { "type": "array", "items": { "type": "string" } },
        "rows": {
            "type": "array",
            "items": { "type": "array", "items": { "type": "string" } }
        },
        "steps": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["title", "detail"],
                "properties": {
                    "title": { "type": "string" },
                    "detail": { "type": "string" }
                },
                "additionalProperties": false
            }
        }
    });
    // Keep variant requirements separate from the backwards-compatible saved-note reader.
    let variant = |kind: &str, required: &[&str], optional: &[&str]| {
        let mut properties = json!({"type":{"type":"string","enum":[kind]}});
        for &key in required.iter().chain(optional) {
            properties[key] = fields[key].clone();
        }
        match kind {
            "callout" => {
                properties["kind"] = json!({"type":"string","enum":["info","you_should_know","exam_tip","warning","definition","example"]});
                properties["title"] = json!({"type":"string"});
            }
            "diagram" => {
                properties["kind"] = json!({"type":"string","enum":["flowchart","architecture","concept_map","state_machine"]})
            }
            _ => {}
        }
        let required: Vec<_> = std::iter::once("type")
            .chain(required.iter().copied())
            .collect();
        json!({"type":"object","required":required,"properties":properties,"additionalProperties":false})
    };
    let block_schema = json!({"anyOf":[
        variant("heading",&["level","text"],&["id"]),
        variant("paragraph",&["spans"],&[]),
        variant("bullet_list",&["items"],&["ordered"]),
        variant("callout",&["kind","title"],&["body","bullets"]),
        variant("code_block",&["language","code"],&["caption"]),
        variant("math_block",&["latex"],&["label","explanation"]),
        variant("diagram",&["kind","nodes"],&["title","caption","direction","edges"]),
        variant("table",&["headers","rows"],&["caption"]),
        variant("timeline",&["steps"],&["title"])
    ]});

    json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": "LectureRightStudyNote",
        "type": "object",
        "required": ["title", "tldr", "key_takeaways", "sections", "glossary", "self_check"],
        "properties": {
            "title": { "type": "string" },
            "module_code": { "type": ["string", "null"] },
            "module_name": { "type": ["string", "null"] },
            "tldr": { "type": "string" },
            "key_takeaways": {
                "type": "array",
                "items": { "type": "string" }
            },
            "sections": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["id", "heading", "blocks"],
                    "properties": {
                        "id": { "type": "string" },
                        "heading": { "type": "string" },
                        "summary": { "type": ["string", "null"] },
                        "blocks": { "type": "array", "items": block_schema }
                    },
                    "additionalProperties": false
                }
            },
            "glossary": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["term", "definition"],
                    "properties": {
                        "term": { "type": "string" },
                        "definition": { "type": "string" }
                    },
                    "additionalProperties": false
                }
            },
            "self_check": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["question", "answer"],
                    "properties": {
                        "question": { "type": "string" },
                        "answer": { "type": "string" }
                    },
                    "additionalProperties": false
                }
            }
        },
        "additionalProperties": false
    })
}

/// Built-in sample lecture note so users can inspect every custom rendered element immediately.
pub fn sample_study_note() -> StudyNote {
    StudyNote {
        schema_version: CURRENT_SCHEMA_VERSION,partial_coverage:false,
        id: "sample-csc2032-dijkstra".to_string(),
        title: "Shortest Paths, Dijkstra's Algorithm & Priority Queues".to_string(),
        module_code: Some("CSC2032".to_string()),
        module_name: "CSC2032 — Algorithm Design & Analysis".to_string(),
        lecture_date: Some("2026-10-14".to_string()),
        duration_minutes: Some(52),
        source: NoteSource::Sample,
        generated_at: "2026-12-16T12:00:00Z".to_string(),
        model: "gemini-4-hydrogen-high".to_string(),
        tldr: "Dijkstra's algorithm solves single-source shortest paths on graphs with non-negative edge weights by greedily settling the closest unsettled vertex via a min-priority queue. With a binary heap it runs in O((V + E) log V), while negative weights break the greedy invariant and require Bellman-Ford.".to_string(),
        key_takeaways: vec![
            "Greedy invariant: once a vertex u is popped with minimum tentative distance, d[u] equals the true shortest path δ(s, u) provided all weights w(u, v) ≥ 0.".to_string(),
            "Binary heap complexity is O((V + E) log V); Fibonacci heap improves decrease-key to amortized O(1) giving O(E + V log V).".to_string(),
            "Edge relaxation updates d[v] = min(d[v], d[u] + w(u, v)) and records predecessor π[v] = u to reconstruct paths.".to_string(),
            "Never apply Dijkstra to graphs with negative edge weights—use Bellman-Ford (O(VE)) or Johnson's reweighting instead.".to_string(),
        ],
        sections: vec![
            NoteSection {
                id: "greedy-invariant".to_string(),
                heading: "1. Problem Formulation & Relaxation".to_string(),
                summary: Some("Formal single-source shortest path setup and the edge relaxation invariant.".to_string()),
                blocks: vec![
                    NoteBlock::Paragraph {
                        spans: vec![
                            InlineSpan::Text("Given a weighted directed graph ".to_string()),
                            InlineSpan::Math("G = (V, E)".to_string()),
                            InlineSpan::Text(" with weight function ".to_string()),
                            InlineSpan::Math("w: E \\rightarrow \\mathbb{R}_{\\geq 0}".to_string()),
                            InlineSpan::Text(" and source vertex ".to_string()),
                            InlineSpan::Math("s \\in V".to_string()),
                            InlineSpan::Text(", compute the shortest-path weight ".to_string()),
                            InlineSpan::Math("\\delta(s, v)".to_string()),
                            InlineSpan::Text(" for every reachable vertex ".to_string()),
                            InlineSpan::Math("v \\in V".to_string()),
                            InlineSpan::Text(".".to_string()),
                        ],
                    },
                    NoteBlock::Callout {
                        kind: CalloutKind::Definition,
                        title: "Edge Relaxation".to_string(),
                        body: vec![
                            InlineSpan::Text("Relaxing an edge ".to_string()),
                            InlineSpan::Math("(u, v)".to_string()),
                            InlineSpan::Text(" tests whether passing through ".to_string()),
                            InlineSpan::Code("u".to_string()),
                            InlineSpan::Text(" improves the best known upper bound ".to_string()),
                            InlineSpan::Math("d[v]".to_string()),
                            InlineSpan::Text(" on the shortest path from ".to_string()),
                            InlineSpan::Math("s".to_string()),
                            InlineSpan::Text(" to ".to_string()),
                            InlineSpan::Math("v".to_string()),
                            InlineSpan::Text(".".to_string()),
                        ],
                        bullets: vec![],
                    },
                    NoteBlock::MathBlock {
                        latex: r"d[v] = \min\left(d[v],\; d[u] + w(u, v)\right), \qquad \delta(s, v) = \min_{p:\, s \leadsto v} \sum_{e \in p} w(e)".to_string(),
                        label: Some("Eq. 1 — Relaxation & Optimal Substructure".to_string()),
                        explanation: Some("Upper-bound property: d[v] ≥ δ(s, v) holds throughout execution; once d[v] reaches δ(s, v) it never changes again.".to_string()),
                    },
                    NoteBlock::Callout {
                        kind: CalloutKind::YouShouldKnow,
                        title: "Why Non-Negative Weights Are Mandatory".to_string(),
                        body: vec![
                            InlineSpan::Text("The correctness proof relies on monotonicity: any path that leaves the settled set ".to_string()),
                            InlineSpan::Math("S".to_string()),
                            InlineSpan::Text(" at some frontier vertex ".to_string()),
                            InlineSpan::Math("y".to_string()),
                            InlineSpan::Text(" already has weight ".to_string()),
                            InlineSpan::Math("d[y] \\geq d[u]".to_string()),
                            InlineSpan::Text(". A negative edge later on that path could drop the total below ".to_string()),
                            InlineSpan::Math("d[u]".to_string()),
                            InlineSpan::Text(", invalidating the settled vertex ".to_string()),
                            InlineSpan::Highlight("after it was already finalized".to_string()),
                            InlineSpan::Text(".".to_string()),
                        ],
                        bullets: vec![],
                    },
                ],
            },
            NoteSection {
                id: "execution-flow".to_string(),
                heading: "2. Algorithm Flow & Implementation".to_string(),
                summary: Some("Execution loop, stale heap entries, and idiomatic Rust implementation.".to_string()),
                blocks: vec![
                    NoteBlock::Diagram {
                        title: Some("Dijkstra Main Loop Flowchart".to_string()),
                        caption: Some("Lazy-deletion binary heap variant (avoids explicit decrease-key).".to_string()),
                        kind: DiagramKind::Flowchart,
                        direction: FlowDirection::TopDown,
                        nodes: vec![
                            DiagramNode {
                                id: "init".into(),
                                label: "Init d[s] = 0, others ∞".into(),
                                sublabel: Some("Push (0, s) into min-heap".into()),
                                shape: NodeShape::StartEnd,
                            },
                            DiagramNode {
                                id: "pop".into(),
                                label: "Pop min (dist, u)".into(),
                                sublabel: None,
                                shape: NodeShape::Process,
                            },
                            DiagramNode {
                                id: "stale".into(),
                                label: "dist > d[u]?".into(),
                                sublabel: Some("Stale heap entry check".into()),
                                shape: NodeShape::Decision,
                            },
                            DiagramNode {
                                id: "relax".into(),
                                label: "Relax all (u, v) ∈ Adj[u]".into(),
                                sublabel: Some("If improved, push (d[v], v)".into()),
                                shape: NodeShape::Highlight,
                            },
                            DiagramNode {
                                id: "done".into(),
                                label: "Return distances & π".into(),
                                sublabel: Some("Heap empty".into()),
                                shape: NodeShape::StartEnd,
                            },
                        ],
                        edges: vec![
                            DiagramEdge { from: "init".into(), to: "pop".into(), label: None, style: EdgeStyle::Solid },
                            DiagramEdge { from: "pop".into(), to: "stale".into(), label: Some("Popped".into()), style: EdgeStyle::Solid },
                            DiagramEdge { from: "pop".into(), to: "done".into(), label: Some("Empty".into()), style: EdgeStyle::Dashed },
                            DiagramEdge { from: "stale".into(), to: "pop".into(), label: Some("Yes (skip)".into()), style: EdgeStyle::Dashed },
                            DiagramEdge { from: "stale".into(), to: "relax".into(), label: Some("No (settle u)".into()), style: EdgeStyle::Solid },
                            DiagramEdge { from: "relax".into(), to: "pop".into(), label: Some("Next".into()), style: EdgeStyle::Solid },
                        ],
                    },
                    NoteBlock::CodeBlock {
                        language: "rust".to_string(),
                        caption: Some("Lazy-deletion Dijkstra with Rust's BinaryHeap (O((V + E) log V))".to_string()),
                        code: r#"use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub fn dijkstra(adj: &[Vec<(usize, u64)>], start: usize) -> Vec<u64> {
    let mut dist = vec![u64::MAX; adj.len()];
    let mut heap = BinaryHeap::new();
    dist[start] = 0;
    heap.push(Reverse((0u64, start)));

    while let Some(Reverse((d, u))) = heap.pop() {
        if d > dist[u] {
            continue; // Skip stale entry
        }
        for &(v, weight) in &adj[u] {
            let next = d.saturating_add(weight);
            if next < dist[v] {
                dist[v] = next;
                heap.push(Reverse((next, v)));
            }
        }
    }
    dist
}"#.to_string(),
                    },
                    NoteBlock::Callout {
                        kind: CalloutKind::ExamTip,
                        title: "Tracing Tables in Exams".to_string(),
                        body: vec![
                            InlineSpan::Text("When hand-tracing Dijkstra on an exam paper, always draw one row per settled vertex showing the settled set ".to_string()),
                            InlineSpan::Math("S".to_string()),
                            InlineSpan::Text(" and every vertex's ".to_string()),
                            InlineSpan::Code("(d[v], π[v])".to_string()),
                            InlineSpan::Text(" pair—marks are awarded per relaxation step even if you make one arithmetic slip.".to_string()),
                        ],
                        bullets: vec![],
                    },
                ],
            },
            NoteSection {
                id: "complexity".to_string(),
                heading: "3. Complexity & Algorithm Comparison".to_string(),
                summary: Some("Choosing the right priority queue and shortest-path algorithm for the graph.".to_string()),
                blocks: vec![
                    NoteBlock::MathBlock {
                        latex: r"T_{\text{binary}}(V, E) = \frac{|V| \log_2 |V| + |E| \log_2 |V|}{1} = \mathcal{O}((|V| + |E|) \log |V|)".to_string(),
                        label: Some("Eq. 2 — Binary Heap Runtime".to_string()),
                        explanation: Some("At most |V| extract-min operations and at most |E| relaxations/pushes, each costing O(log V).".to_string()),
                    },
                    NoteBlock::Table {
                        caption: Some("Shortest-Path Algorithms at a Glance".to_string()),
                        headers: vec![
                            "Algorithm".into(),
                            "Weights".into(),
                            "Time Complexity".into(),
                            "When to Use".into(),
                        ],
                        rows: vec![
                            vec!["BFS".into(), "Unweighted (w = 1)".into(), "O(V + E)".into(), "Hop-count shortest path".into()],
                            vec!["DAG-SP".into(), "Any (incl. negative)".into(), "O(V + E)".into(), "Acyclic graphs (toposort)".into()],
                            vec!["Dijkstra (Binary Heap)".into(), "Non-negative (w ≥ 0)".into(), "O((V + E) log V)".into(), "Default for road/network graphs".into()],
                            vec!["Bellman-Ford".into(), "Any + detects neg. cycles".into(), "O(VE)".into(), "Negative edges / arbitrage".into()],
                        ],
                    },
                    NoteBlock::Timeline {
                        title: Some("Correctness Proof Sketch (Loop Invariant)".to_string()),
                        steps: vec![
                            TimelineStep {
                                title: "Base Case (S = ∅)".into(),
                                detail: "Source s has d[s] = 0 = δ(s, s) and is popped first, establishing the invariant trivially.".into(),
                            },
                            TimelineStep {
                                title: "Inductive Assumption".into(),
                                detail: "Assume for every vertex x already in S that d[x] = δ(s, x); suppose u is the first vertex settled with d[u] > δ(s, u).".into(),
                            },
                            TimelineStep {
                                title: "First Frontier Crossing".into(),
                                detail: "On a true shortest path p: s ↝ u, let (x, y) be the first edge leaving S. Since x ∈ S was already relaxed, d[y] = δ(s, y).".into(),
                            },
                            TimelineStep {
                                title: "Contradiction via w ≥ 0".into(),
                                detail: "Non-negative weights force δ(s, y) ≤ δ(s, u) < d[u], so d[y] < d[u]—contradicting that u had the minimum tentative distance in Q.".into(),
                            },
                        ],
                    },
                    NoteBlock::Callout {
                        kind: CalloutKind::Info,
                        title: "Welcome to LectureRight".to_string(),
                        body: vec![
                            InlineSpan::Text("This sample note demonstrates every custom LectureRight block (headings, inline math, 2D equations, flowcharts, syntax-highlighted code, callouts, tables, timelines, glossary, and self-check cards). Click ".to_string()),
                            InlineSpan::Bold("All Lectures".to_string()),
                            InlineSpan::Text(" in the sidebar to sign into Newcastle ReCap.".to_string()),
                        ],
                        bullets: vec![],
                    },
                ],
            },
        ],
        glossary: vec![
            GlossaryTerm {
                term: "Relaxation".into(),
                definition: "Updating d[v] ← min(d[v], d[u] + w(u, v)) along edge (u, v) to tighten the shortest-path upper bound.".into(),
            },
            GlossaryTerm {
                term: "Optimal Substructure".into(),
                definition: "Any subpath of a shortest path is itself a shortest path between its endpoints.".into(),
            },
            GlossaryTerm {
                term: "Lazy Deletion".into(),
                definition: "Pushing updated (dist, v) pairs into a binary heap and discarding popped entries where dist > d[v], avoiding decrease-key.".into(),
            },
            GlossaryTerm {
                term: "Negative-Weight Cycle".into(),
                definition: "A cycle whose edge weights sum to < 0; makes shortest paths undefined (-∞) for reachable vertices.".into(),
            },
        ],
        self_check: vec![
            CheckQuestion {
                question: "Why does adding a large constant C to every edge weight NOT fix Dijkstra on graphs with negative edges?".into(),
                answer: "Because paths with more edges receive a larger total penalty (k·C for a k-edge path), changing which path is shortest. Johnson's algorithm uses a potential function h(v) instead so reweighted path shifts depend only on endpoints.".into(),
            },
            CheckQuestion {
                question: "With lazy deletion in a binary heap, how large can the heap grow and does it hurt asymptotic complexity?".into(),
                answer: "The heap can hold up to O(E) entries, so each push/pop takes O(log E). Since E ≤ V², log E ≤ 2 log V = O(log V), keeping total time O((V + E) log V).".into(),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_note_roundtrips_json() {
        let note = sample_study_note();
        let json = serde_json::to_string_pretty(&note).unwrap();
        let decoded: StudyNote = serde_json::from_str(&json).unwrap();
        assert_eq!(note, decoded);
    }

    #[test]
    fn schema_is_valid_json_object() {
        let schema = study_note_json_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema["properties"]["sections"].is_object());
    }
}

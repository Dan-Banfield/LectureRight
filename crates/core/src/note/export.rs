//! Clean portable Markdown exporter for `StudyNote`.

use crate::note::ast::{
    EdgeStyle, FlowDirection, InlineSpan, ListItem, NodeShape, NoteBlock, StudyNote,
};

pub fn to_markdown(note: &StudyNote) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", note.title));

    let mut meta_parts = vec![format!("**Module:** {}", note.module_name)];
    if let Some(date) = &note.lecture_date {
        meta_parts.push(format!("**Date:** {date}"));
    }
    if let Some(mins) = note.duration_minutes {
        meta_parts.push(format!("**Duration:** {mins} min"));
    }
    out.push_str(&meta_parts.join(" · "));
    out.push_str("\n\n");

    if note.partial_coverage {
        out.push_str("> **Partial coverage.** The AI received only part of the lecture. Review the full cached transcript.\n\n");
    }
    render_summary(note, &mut out);

    if !note.glossary.is_empty() {
        out.push_str("## Glossary\n\n");
        for term in &note.glossary {
            out.push_str(&format!("- **{}:** {}\n", term.term, term.definition));
        }
        out.push('\n');
    }

    if !note.self_check.is_empty() {
        out.push_str("## Self-Check Questions\n\n");
        for (i, q) in note.self_check.iter().enumerate() {
            out.push_str(&format!(
                "{}. **{}**\n   > {}\n\n",
                i + 1,
                q.question,
                q.answer
            ));
        }
    }

    out
}

/// Estimate the main reading column, excluding glossary and recall exercises.
pub fn reading_minutes(note: &StudyNote) -> usize {
    const WORDS_PER_MINUTE: usize = 200;
    let mut summary = String::new();
    render_summary(note, &mut summary);
    summary
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
        .div_ceil(WORDS_PER_MINUTE)
        .max(1)
}

fn render_summary(note: &StudyNote, out: &mut String) {
    out.push_str(&format!("> **TL;DR:** {}\n\n", note.tldr));

    if !note.key_takeaways.is_empty() {
        out.push_str("## Key Takeaways\n\n");
        for t in &note.key_takeaways {
            out.push_str(&format!("- {t}\n"));
        }
        out.push('\n');
    }

    for section in &note.sections {
        out.push_str(&format!("## {}\n\n", section.heading));
        if let Some(summary) = &section.summary {
            out.push_str(&format!("*{summary}*\n\n"));
        }
        for block in &section.blocks {
            render_block(block, out);
            out.push('\n');
        }
    }
}

fn delimiter(text: &str, min: usize) -> String {
    let longest = text
        .split(|ch| ch != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    "`".repeat(min.max(longest + 1))
}

fn table_row(row: &[String]) -> String {
    row.iter()
        .map(|cell| {
            let mut out = String::new();
            let mut slashes = 0;
            for c in cell.replace("\r\n", "\n").chars() {
                if c == '|' && slashes % 2 == 0 {
                    out.push('\\');
                }
                if matches!(c, '\n' | '\r') {
                    out.push_str("<br>")
                } else {
                    out.push(c)
                }
                slashes = if c == '\\' { slashes + 1 } else { 0 };
            }
            out
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

// Mermaid reserves words such as "end" and interprets punctuation as syntax.
// Use one reversible namespace for unsafe IDs, including the prefix itself.
fn mermaid_id(id: &str) -> String {
    if id.starts_with("lr_")
        || !id.starts_with(|c: char| c.is_ascii_alphabetic())
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || matches!(
            id.to_ascii_lowercase().as_str(),
            "end"
                | "graph"
                | "flowchart"
                | "subgraph"
                | "direction"
                | "class"
                | "style"
                | "click"
                | "default"
        )
    {
        use std::fmt::Write;
        let mut out = String::from("lr_");
        for b in id.bytes() {
            write!(out, "{b:02x}").unwrap();
        }
        out
    } else {
        id.into()
    }
}

fn mermaid_label(label: &str) -> String {
    let mut out = String::new();
    for c in label.replace("\r\n", "\n").chars() {
        match c {
            '\n' | '\r' => out.push_str("<br/>"),
            '"' | '|' | '#' | '<' | '>' | '`' | '&' | '\\' => {
                out.push_str(&format!("#{};", c as u32))
            }
            _ => out.push(c),
        }
    }
    out
}

fn render_block(block: &NoteBlock, out: &mut String) {
    match block {
        NoteBlock::Heading { level, text, .. } => {
            let hashes = "#".repeat((*level).clamp(2, 4) as usize);
            out.push_str(&format!("{hashes} {text}\n"));
        }
        NoteBlock::Paragraph { spans } => {
            out.push_str(&render_spans(spans));
            out.push('\n');
        }
        NoteBlock::BulletList { ordered, items } => {
            render_list_items(items, *ordered, 0, out);
        }
        NoteBlock::Callout {
            kind,
            title,
            body,
            bullets,
        } => {
            out.push_str(&format!("> **[{}] {}**\n", kind.badge_label(), title));
            if !body.is_empty() {
                out.push_str(&format!("> {}\n", render_spans(body)));
            }
            for b in bullets {
                out.push_str(&format!("> - {}\n", render_spans(b)));
            }
        }
        NoteBlock::CodeBlock {
            language,
            caption,
            code,
        } => {
            if let Some(cap) = caption {
                out.push_str(&format!("*{cap}*\n"));
            }
            let fence = delimiter(code, 3);
            let language = language.replace(['`', '\n', '\r'], "");
            out.push_str(&format!("{fence}{language}\n{code}\n{fence}\n"));
        }
        NoteBlock::MathBlock {
            latex,
            label,
            explanation,
        } => {
            out.push_str(&format!("$$\n{latex}\n$$\n"));
            if let Some(lbl) = label {
                out.push_str(&format!("*{lbl}*\n"));
            }
            if let Some(exp) = explanation {
                out.push_str(&format!("{exp}\n"));
            }
        }
        NoteBlock::Diagram {
            title,
            caption,
            direction,
            nodes,
            edges,
            ..
        } => {
            if let Some(t) = title {
                out.push_str(&format!("**{t}**\n"));
            }
            let dir = match direction {
                FlowDirection::TopDown => "TD",
                FlowDirection::LeftRight => "LR",
            };
            out.push_str(&format!("```mermaid\nflowchart {dir}\n"));
            for n in nodes {
                let text = match &n.sublabel {
                    Some(sub) => format!("{} — {}", n.label, sub),
                    None => n.label.clone(),
                };
                let (l, r) = match n.shape {
                    NodeShape::StartEnd => ("([", "])"),
                    NodeShape::Decision => ("{", "}"),
                    NodeShape::Data => ("[/", "/]"),
                    NodeShape::Process | NodeShape::Highlight => ("[", "]"),
                };
                out.push_str(&format!(
                    "    {}{}\"{}\"{}\n",
                    mermaid_id(&n.id),
                    l,
                    mermaid_label(&text),
                    r
                ));
            }
            for e in edges {
                let arrow = match e.style {
                    EdgeStyle::Solid => "-->",
                    EdgeStyle::Dashed => "-.->",
                };
                let label = e
                    .label
                    .as_ref()
                    .map(|text| format!("|\"{}\"|", mermaid_label(text)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "    {} {arrow}{label} {}\n",
                    mermaid_id(&e.from),
                    mermaid_id(&e.to)
                ));
            }
            out.push_str("```\n");
            if let Some(cap) = caption {
                out.push_str(&format!("*{cap}*\n"));
            }
        }
        NoteBlock::Table {
            caption,
            headers,
            rows,
        } => {
            if let Some(cap) = caption {
                out.push_str(&format!("*{cap}*\n\n"));
            }
            if !headers.is_empty() {
                out.push_str(&format!("| {} |\n", table_row(headers)));
                let sep = vec!["---"; headers.len()].join(" | ");
                out.push_str(&format!("| {sep} |\n"));
            }
            for row in rows {
                out.push_str(&format!("| {} |\n", table_row(row)));
            }
        }
        NoteBlock::Timeline { title, steps } => {
            if let Some(t) = title {
                out.push_str(&format!("**{t}**\n\n"));
            }
            for (i, s) in steps.iter().enumerate() {
                out.push_str(&format!("{}. **{}** — {}\n", i + 1, s.title, s.detail));
            }
        }
    }
}

fn render_list_items(items: &[ListItem], ordered: bool, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    for (i, item) in items.iter().enumerate() {
        let marker = if ordered {
            format!("{}.", i + 1)
        } else {
            "-".to_string()
        };
        out.push_str(&format!("{indent}{marker} {}\n", render_spans(&item.spans)));
        if !item.children.is_empty() {
            render_list_items(&item.children, false, depth + 1, out);
        }
    }
}

pub fn render_spans(spans: &[InlineSpan]) -> String {
    let mut s = String::new();
    for span in spans {
        match span {
            InlineSpan::Text(t) => s.push_str(t),
            InlineSpan::Bold(t) => s.push_str(&format!("**{t}**")),
            InlineSpan::Italic(t) => s.push_str(&format!("*{t}*")),
            InlineSpan::Code(t) => {
                let fence = delimiter(t, 1);
                let pad = if t.starts_with('`')
                    || t.ends_with('`')
                    || (t.starts_with(' ') && t.ends_with(' ') && !t.trim().is_empty())
                {
                    " "
                } else {
                    ""
                };
                s.push_str(&format!("{fence}{pad}{t}{pad}{fence}"));
            }
            InlineSpan::Math(t) => s.push_str(&format!("${t}$")),
            InlineSpan::Highlight(t) => s.push_str(&format!("=={t}==")),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::ast::sample_study_note;

    #[test]
    fn escapes_only_the_relevant_context() {
        assert_eq!(
            render_spans(&[
                InlineSpan::Code("`a``".into()),
                InlineSpan::Math("x|y".into())
            ]),
            "``` `a`` ```$x|y$"
        );
        assert_eq!(
            table_row(&["a|b\r\nc".into(), r"x\|y".into()]),
            r"a\|b<br>c | x\|y"
        );
        let mut out = String::new();
        render_block(
            &NoteBlock::CodeBlock {
                language: "rust".into(),
                code: "a\n```\nb".into(),
                caption: None,
            },
            &mut out,
        );
        assert_eq!(out, "````rust\na\n```\nb\n````\n");
        let block:NoteBlock=serde_json::from_value(serde_json::json!({
            "type":"diagram","nodes":[{"id":"end","label":"a\"b"},{"id":"a b","label":"x"}],
            "edges":[{"from":"end","to":"a b","label":"x|y","style":"dashed"},{"from":"a b","to":"end"}]
        })).unwrap();
        render_block(&block, &mut out);
        assert!(out.contains("a#34;b"));
        assert!(out.contains("lr_656e64 -.->|\"x#124;y\"| lr_612062"));
        assert!(out.contains("lr_612062 --> lr_656e64"));
    }

    #[test]
    fn reading_time_rounds_up_and_excludes_reference_material() {
        let mut note = sample_study_note();
        note.sections.clear();
        note.key_takeaways.clear();
        note.glossary[0].definition = "term ".repeat(500);
        note.self_check[0].answer = "answer ".repeat(500);
        note.tldr = "short".into();
        assert_eq!(reading_minutes(&note), 1);
        note.tldr = "word ".repeat(201);
        assert_eq!(reading_minutes(&note), 2);
    }

    #[test]
    fn exports_markdown_with_all_sections() {
        let md = to_markdown(&sample_study_note());
        assert!(md.contains("# Shortest Paths"));
        assert!(md.contains("```mermaid"));
        assert!(md.contains("```rust"));
        assert!(md.contains("$$"));
        assert!(md.contains("## Glossary"));
        assert!(md.contains("## Self-Check Questions"));
    }
}

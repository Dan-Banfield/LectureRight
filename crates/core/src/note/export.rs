//! Clean portable Markdown exporter for `StudyNote`.

use crate::note::ast::{FlowDirection, InlineSpan, ListItem, NodeShape, NoteBlock, StudyNote};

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
            out.push_str(&format!("```{language}\n{code}\n```\n"));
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
                    n.id,
                    l,
                    text.replace('"', "'"),
                    r
                ));
            }
            for e in edges {
                match &e.label {
                    Some(lbl) => out.push_str(&format!("    {} -->|{}| {}\n", e.from, lbl, e.to)),
                    None => out.push_str(&format!("    {} --> {}\n", e.from, e.to)),
                }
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
                out.push_str(&format!("| {} |\n", headers.join(" | ")));
                let sep = vec!["---"; headers.len()].join(" | ");
                out.push_str(&format!("| {sep} |\n"));
            }
            for row in rows {
                out.push_str(&format!("| {} |\n", row.join(" | ")));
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
            InlineSpan::Code(t) => s.push_str(&format!("`{t}`")),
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

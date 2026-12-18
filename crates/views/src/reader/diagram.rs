//! Pure-GPUI flowchart / architecture / state-machine canvas renderer.
//! Paints routed edges, dashed paths, arrowheads, and diamond outlines via GPUI `PathBuilder`
//! overlaid with crisp Sonora-styled node cards and edge label pills.

use gpui::{
    App, FontWeight, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    StatefulInteractiveElement, Styled, canvas, div, point, prelude::FluentBuilder as _, px,
};
use lectureright_core::note::{
    DiagramEdge, DiagramKind, DiagramNode, EdgeStyle, FlowDirection, NodeShape, Point2,
    diagram::layout_with_sizes,
};
use ui::{ActiveTheme as _, Badge, Icon, LEADING, SonoraTextExt as _, Text};

fn node_text_width(shape: NodeShape, width: f32) -> f32 {
    // A centered rectangle fits inside a diamond when the sum of its
    // width and height fractions is at most one. Leave room for the outline.
    if shape == NodeShape::Decision {
        (width * 0.6 - 16.0).floor()
    } else {
        width - 24.0
    }
}

pub fn render_diagram_block(
    block_key: &str,
    (title, caption): (Option<&str>, Option<&str>),
    kind: DiagramKind,
    direction: FlowDirection,
    (nodes, edges): (&[DiagramNode], &[DiagramEdge]),
    available_width: f32,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let text = gpui::WindowTextSystem::new(cx.text_system().clone());
    let line_height = |step: Text| (f32::from(step.size(theme.font_size)) * LEADING).ceil();
    let measure = |label: &str, step: Text, weight: FontWeight, width: Option<f32>| {
        let mut font = gpui::font(theme.font_family);
        font.weight = weight;
        let run = gpui::TextRun {
            len: label.len(),
            font,
            color: theme.muted_foreground,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let lines = text
            .shape_text(
                label.to_owned().into(),
                step.size(theme.font_size),
                &[run],
                width.map(px),
                None,
            )
            .unwrap_or_default();
        let mut measured_width = 0.0_f32;
        let mut measured_height = 0.0;
        for line in lines {
            let size = line.size(px(line_height(step)));
            measured_width = measured_width.max(f32::from(size.width).ceil());
            measured_height += f32::from(size.height);
        }
        (measured_width, measured_height)
    };
    let measure_node = |node: &DiagramNode| {
        let label = |width| measure(&node.label, Text::Small, FontWeight::SEMIBOLD, width);
        let sublabel = |width| {
            node.sublabel.as_deref().map_or((0.0, 0.0), |s| {
                measure(s, Text::Tiny, FontWeight::NORMAL, width)
            })
        };
        let natural_width = label(None).0.max(sublabel(None).0);
        let content_width = (natural_width + 2.0).clamp(112.0, 216.0);
        let width = if node.shape == NodeShape::Decision {
            ((content_width + 16.0) / 0.6).ceil()
        } else {
            content_width + 24.0
        };
        let wrap_width = Some(node_text_width(node.shape, width) - 1.0);
        let text_height = label(wrap_width).1
            + sublabel(wrap_width).1
            + if node.sublabel.is_some() { 2.0 } else { 0.0 };
        let height = if node.shape == NodeShape::Decision {
            ((text_height + 12.0) / 0.4).ceil()
        } else {
            (text_height + 16.0).max(if node.sublabel.is_some() { 60.0 } else { 46.0 })
        };
        (width, height)
    };
    let measure_label = |label: &str| {
        let natural_width = measure(label, Text::Tiny, FontWeight::MEDIUM, None).0;
        let width = (natural_width + 2.0).clamp(18.0, 240.0);
        let height = measure(label, Text::Tiny, FontWeight::MEDIUM, Some(width - 1.0)).1;
        (width + 16.0, (height + 6.0).max(20.0))
    };
    let mut graph = layout_with_sizes(nodes, edges, direction, measure_node, measure_label);
    // Account for the diagram card's padding and border.
    if direction == FlowDirection::LeftRight && graph.width > available_width - 34.0 {
        let vertical = layout_with_sizes(
            nodes,
            edges,
            FlowDirection::TopDown,
            measure_node,
            measure_label,
        );
        if vertical.width < graph.width {
            graph = vertical;
        }
    }

    let kind_badge = match kind {
        DiagramKind::Flowchart => "FLOWCHART",
        DiagramKind::Architecture => "ARCHITECTURE",
        DiagramKind::ConceptMap => "CONCEPT MAP",
        DiagramKind::StateMachine => "STATE MACHINE",
    };

    let edges_for_paint = graph.edges.clone();
    let nodes_for_paint = graph.nodes.clone();
    let edge_color = theme.muted_foreground.opacity(0.85);
    let back_edge_color = theme.status_info.opacity(0.85);
    let decision_stroke = theme.foreground.opacity(0.55);
    let decision_fill = theme.background;

    let vector_layer = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);

            // Paint edges and arrowheads.
            for edge in &edges_for_paint {
                let color = if edge.is_back_edge {
                    back_edge_color
                } else {
                    edge_color
                };

                if edge.points.len() >= 2 {
                    match edge.style {
                        EdgeStyle::Solid => {
                            let mut pb = PathBuilder::stroke(px(1.75));
                            pb.move_to(point(px(ox + edge.points[0].x), px(oy + edge.points[0].y)));
                            for pt in &edge.points[1..] {
                                pb.line_to(point(px(ox + pt.x), px(oy + pt.y)));
                            }
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, color);
                            }
                        }
                        EdgeStyle::Dashed => {
                            for seg in edge.points.windows(2) {
                                paint_dashed_segment(
                                    ox, oy, seg[0], seg[1], 6.0, 4.5, color, window,
                                );
                            }
                        }
                    }

                    // Filled arrowhead triangle
                    let [a, b, c] = edge.arrow_head;
                    let mut head = PathBuilder::fill();
                    head.move_to(point(px(ox + a.x), px(oy + a.y)));
                    head.line_to(point(px(ox + b.x), px(oy + b.y)));
                    head.line_to(point(px(ox + c.x), px(oy + c.y)));
                    head.close();
                    if let Ok(path) = head.build() {
                        window.paint_path(path, color);
                    }
                }
            }

            // Paint diamond silhouettes for `Decision` nodes behind their text.
            for node in &nodes_for_paint {
                if node.shape == NodeShape::Decision {
                    let cx_p = ox + node.x + node.width * 0.5;
                    let cy_p = oy + node.y + node.height * 0.5;
                    let top = point(px(cx_p), px(oy + node.y));
                    let right = point(px(ox + node.x + node.width), px(cy_p));
                    let bottom = point(px(cx_p), px(oy + node.y + node.height));
                    let left = point(px(ox + node.x), px(cy_p));

                    let mut fill_pb = PathBuilder::fill();
                    fill_pb.move_to(top);
                    fill_pb.line_to(right);
                    fill_pb.line_to(bottom);
                    fill_pb.line_to(left);
                    fill_pb.close();
                    if let Ok(path) = fill_pb.build() {
                        window.paint_path(path, decision_fill);
                    }

                    let mut stroke_pb = PathBuilder::stroke(px(1.5));
                    stroke_pb.move_to(top);
                    stroke_pb.line_to(right);
                    stroke_pb.line_to(bottom);
                    stroke_pb.line_to(left);
                    stroke_pb.close();
                    if let Ok(path) = stroke_pb.build() {
                        window.paint_path(path, decision_stroke);
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    let diagram_surface = div()
        .relative()
        .flex_none()
        .mx_auto()
        .w(px(graph.width))
        .h(px(graph.height))
        .child(vector_layer)
        .children(graph.nodes.iter().map(|node| {
            let (bg, border, radius, border_w) = match node.shape {
                NodeShape::StartEnd => (
                    theme.background,
                    theme.foreground.opacity(0.6),
                    px(node.height.min(46.0) * 0.5),
                    true,
                ),
                NodeShape::Process => (theme.background, theme.border, theme.radius, true),
                NodeShape::Decision => (
                    gpui::Hsla::transparent_black(),
                    gpui::Hsla::transparent_black(),
                    px(0.0),
                    false,
                ),
                NodeShape::Data => (
                    theme.table_active,
                    theme.table_active_border.opacity(0.7),
                    px(4.0),
                    true,
                ),
                NodeShape::Highlight => (
                    theme.primary.opacity(0.10),
                    theme.foreground.opacity(0.75),
                    theme.radius,
                    true,
                ),
            };

            div()
                .absolute()
                .left(px(node.x))
                .top(px(node.y))
                .w(px(node.width))
                .h(px(node.height))
                .rounded(radius)
                .bg(bg)
                .when(border_w, |d| d.border_1().border_color(border))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .child(
                    div()
                        .w(px(node_text_width(node.shape, node.width)))
                        .flex_none()
                        .whitespace_normal()
                        .text_center()
                        .text_step(Text::Small, theme.font_size)
                        .line_height(px(line_height(Text::Small)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(node.label.clone()),
                )
                .when_some(node.sublabel.clone(), |d, sub| {
                    d.child(
                        div()
                            .w(px(node_text_width(node.shape, node.width)))
                            .flex_none()
                            .whitespace_normal()
                            .text_center()
                            .text_step(Text::Tiny, theme.font_size)
                            .line_height(px(line_height(Text::Tiny)))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(theme.muted_foreground)
                            .child(sub),
                    )
                })
        }))
        .children(graph.edges.iter().filter_map(|edge| {
            let label = edge.label.as_ref()?;
            let pos = edge.label_pos?;

            Some(
                div()
                    .absolute()
                    .left(px(pos.x - edge.label_width * 0.5))
                    .top(px(pos.y - edge.label_height * 0.5))
                    .w(px(edge.label_width))
                    .h(px(edge.label_height))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(edge.label_height.min(24.0) * 0.5))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .text_step(Text::Tiny, theme.font_size)
                    .line_height(px(line_height(Text::Tiny)))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .w(px(edge.label_width - 16.0))
                            .flex_none()
                            .whitespace_normal()
                            .text_center()
                            .child(label.clone()),
                    ),
            )
        }));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(theme.radius)
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(8.0))
                .child(Badge::text(kind_badge).flex_none().h_auto().min_h(px(18.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .gap(px(5.0))
                        .text_step(Text::Label, theme.font_size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(div().flex_none().child(Icon::GitBranch.glyph()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .child(title.unwrap_or("Diagram").to_string()),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .id(gpui::SharedString::from(format!("diagram-{block_key}")))
                .min_w_0()
                .overflow_x_scroll()
                .flex()
                .items_center()
                .py(px(4.0))
                .child(diagram_surface),
        )
        .when_some(caption, |d, cap| {
            d.child(
                div()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(theme.table_row_border)
                    .text_step(Text::Small, theme.font_size)
                    .text_color(theme.muted_foreground)
                    .child(cap.to_string()),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn paint_dashed_segment(
    ox: f32,
    oy: f32,
    a: Point2,
    b: Point2,
    dash: f32,
    gap: f32,
    color: gpui::Hsla,
    window: &mut gpui::Window,
) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let total = dx.hypot(dy);
    if total < 1.0 {
        return;
    }
    let ux = dx / total;
    let uy = dy / total;
    let mut dist = 0.0;
    while dist < total {
        let seg_end = (dist + dash).min(total);
        let mut pb = PathBuilder::stroke(px(1.5));
        pb.move_to(point(px(ox + a.x + ux * dist), px(oy + a.y + uy * dist)));
        pb.line_to(point(
            px(ox + a.x + ux * seg_end),
            px(oy + a.y + uy * seg_end),
        ));
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
        dist += dash + gap;
    }
}

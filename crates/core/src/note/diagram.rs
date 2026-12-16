//! Pure-Rust Sugiyama-style layered flowchart & architecture layout engine.
//! Computes deterministic node bounding boxes, routed polylines, arrowhead triangles,
//! and edge label anchors for direct GPUI canvas painting.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::note::ast::{DiagramEdge, DiagramNode, EdgeStyle, FlowDirection, NodeShape};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutNode {
    pub id: String,
    pub label: String,
    pub sublabel: Option<String>,
    pub shape: NodeShape,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl LayoutNode {
    pub fn center(&self) -> Point2 {
        Point2 {
            x: self.x + self.width * 0.5,
            y: self.y + self.height * 0.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutEdge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub style: EdgeStyle,
    pub is_back_edge: bool,
    pub points: Vec<Point2>,
    pub arrow_head: [Point2; 3],
    pub label_pos: Option<Point2>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutGraph {
    pub width: f32,
    pub height: f32,
    pub nodes: Vec<LayoutNode>,
    pub edges: Vec<LayoutEdge>,
}

const NODE_MIN_W: f32 = 136.0;
const NODE_MAX_W: f32 = 220.0;
const NODE_BASE_H: f32 = 46.0;
const NODE_SUB_H: f32 = 60.0;
const LAYER_GAP_Y: f32 = 58.0;
const LAYER_GAP_X: f32 = 72.0;
const SIBLING_GAP_X: f32 = 34.0;
const SIBLING_GAP_Y: f32 = 28.0;
const PADDING: f32 = 28.0;

pub fn layout_diagram(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    direction: FlowDirection,
) -> LayoutGraph {
    if nodes.is_empty() {
        return LayoutGraph {
            width: 240.0,
            height: 120.0,
            nodes: Vec::new(),
            edges: Vec::new(),
        };
    }

    let id_to_idx: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();

    // Build adjacency and detect DFS back-edges so cyclic flowcharts lay out cleanly.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut valid_edges: Vec<(usize, usize, &DiagramEdge)> = Vec::new();
    for edge in edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) {
            if u != v {
                adj[u].push(v);
                valid_edges.push((u, v, edge));
            }
        }
    }

    let back_edges = find_back_edges(nodes.len(), &adj);

    // Build acyclic graph for topological layering.
    let mut dag_adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut in_deg: Vec<usize> = vec![0; nodes.len()];
    for &(u, v, _) in &valid_edges {
        if back_edges.contains(&(u, v)) {
            continue;
        }
        dag_adj[u].push(v);
        in_deg[v] += 1;
    }

    // Kahn longest-path layering.
    let mut layer = vec![0usize; nodes.len()];
    let mut queue = VecDeque::new();
    for (i, &deg) in in_deg.iter().enumerate() {
        if deg == 0 {
            queue.push_back(i);
        }
    }
    let mut visited = 0usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        for &v in &dag_adj[u] {
            layer[v] = layer[v].max(layer[u] + 1);
            in_deg[v] = in_deg[v].saturating_sub(1);
            if in_deg[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    if visited < nodes.len() {
        // Safety fallback for any disconnected cycle.
        for (i, l) in layer.iter_mut().enumerate() {
            if *l == 0 && i > 0 {
                *l = i.min(4);
            }
        }
    }

    let max_layer = layer.iter().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
    for (idx, &l) in layer.iter().enumerate() {
        layers[l].push(idx);
    }

    // 2 passes of barycenter crossing reduction.
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for &(u, v, _) in &valid_edges {
        if !back_edges.contains(&(u, v)) {
            parents[v].push(u);
        }
    }
    for _ in 0..2 {
        for l in 1..layers.len() {
            let prev_pos: HashMap<usize, f32> = layers[l - 1]
                .iter()
                .enumerate()
                .map(|(pos, &idx)| (idx, pos as f32))
                .collect();
            layers[l].sort_by(|&a, &b| {
                let avg = |node: usize| -> f32 {
                    let ps: Vec<f32> = parents[node]
                        .iter()
                        .filter_map(|p| prev_pos.get(p).copied())
                        .collect();
                    if ps.is_empty() {
                        f32::MAX
                    } else {
                        ps.iter().sum::<f32>() / ps.len() as f32
                    }
                };
                avg(a)
                    .partial_cmp(&avg(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }

    // Estimate each node's box dimensions cleanly from label/sublabel lengths.
    let dims: Vec<(f32, f32)> = nodes
        .iter()
        .map(|n| {
            let label_w = n.label.chars().count() as f32 * 7.6 + 34.0;
            let sub_w = n
                .sublabel
                .as_ref()
                .map(|s| s.chars().count() as f32 * 6.4 + 28.0)
                .unwrap_or(0.0);
            let mut w = label_w.max(sub_w).clamp(NODE_MIN_W, NODE_MAX_W);
            let mut h = if n.sublabel.is_some() {
                NODE_SUB_H
            } else {
                NODE_BASE_H
            };
            if n.shape == NodeShape::Decision {
                w = (w + 22.0).min(NODE_MAX_W + 20.0);
                h += 12.0;
            }
            (w, h)
        })
        .collect();

    // Place nodes according to FlowDirection.
    let mut placed: Vec<LayoutNode> = vec![
        LayoutNode {
            id: String::new(),
            label: String::new(),
            sublabel: None,
            shape: NodeShape::Process,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        nodes.len()
    ];

    let (total_w, total_h) = match direction {
        FlowDirection::TopDown => {
            let layer_widths: Vec<f32> = layers
                .iter()
                .map(|row| {
                    let sum: f32 = row.iter().map(|&i| dims[i].0).sum();
                    sum + SIBLING_GAP_X * row.len().saturating_sub(1) as f32
                })
                .collect();
            let max_row_w = layer_widths.iter().copied().fold(0.0_f32, f32::max);
            let mut y = PADDING;
            for (l_idx, row) in layers.iter().enumerate() {
                let row_h = row
                    .iter()
                    .map(|&i| dims[i].1)
                    .fold(NODE_BASE_H, f32::max);
                let mut x = PADDING + (max_row_w - layer_widths[l_idx]) * 0.5;
                for &idx in row {
                    let (w, h) = dims[idx];
                    placed[idx] = LayoutNode {
                        id: nodes[idx].id.clone(),
                        label: nodes[idx].label.clone(),
                        sublabel: nodes[idx].sublabel.clone(),
                        shape: nodes[idx].shape,
                        x,
                        y: y + (row_h - h) * 0.5,
                        width: w,
                        height: h,
                    };
                    x += w + SIBLING_GAP_X;
                }
                y += row_h + LAYER_GAP_Y;
            }
            let total_w = max_row_w + PADDING * 2.0 + if back_edges.is_empty() { 0.0 } else { 54.0 };
            let total_h = (y - LAYER_GAP_Y + PADDING).max(120.0);
            (total_w, total_h)
        }
        FlowDirection::LeftRight => {
            let col_heights: Vec<f32> = layers
                .iter()
                .map(|col| {
                    let sum: f32 = col.iter().map(|&i| dims[i].1).sum();
                    sum + SIBLING_GAP_Y * col.len().saturating_sub(1) as f32
                })
                .collect();
            let max_col_h = col_heights.iter().copied().fold(0.0_f32, f32::max);
            let mut x = PADDING;
            for (l_idx, col) in layers.iter().enumerate() {
                let col_w = col
                    .iter()
                    .map(|&i| dims[i].0)
                    .fold(NODE_MIN_W, f32::max);
                let mut y = PADDING + (max_col_h - col_heights[l_idx]) * 0.5;
                for &idx in col {
                    let (w, h) = dims[idx];
                    placed[idx] = LayoutNode {
                        id: nodes[idx].id.clone(),
                        label: nodes[idx].label.clone(),
                        sublabel: nodes[idx].sublabel.clone(),
                        shape: nodes[idx].shape,
                        x: x + (col_w - w) * 0.5,
                        y,
                        width: w,
                        height: h,
                    };
                    y += h + SIBLING_GAP_Y;
                }
                x += col_w + LAYER_GAP_X;
            }
            let total_w = (x - LAYER_GAP_X + PADDING).max(240.0);
            let total_h = max_col_h + PADDING * 2.0 + if back_edges.is_empty() { 0.0 } else { 44.0 };
            (total_w, total_h)
        }
    };

    // Route edges with clean orthogonal-stepped waypoints & right-gutter loopbacks for back-edges.
    let mut back_lane = 0usize;
    let mut laid_edges = Vec::with_capacity(valid_edges.len());

    for &(u, v, edge) in &valid_edges {
        let src = &placed[u];
        let dst = &placed[v];
        let is_back = back_edges.contains(&(u, v));

        let points = match (direction, is_back) {
            (FlowDirection::TopDown, false) => {
                let p0 = Point2 {
                    x: src.x + src.width * 0.5,
                    y: src.y + src.height,
                };
                let p3 = Point2 {
                    x: dst.x + dst.width * 0.5,
                    y: dst.y,
                };
                if (p0.x - p3.x).abs() < 2.0 {
                    vec![p0, p3]
                } else {
                    let mid_y = (p0.y + p3.y) * 0.5;
                    vec![
                        p0,
                        Point2 { x: p0.x, y: mid_y },
                        Point2 { x: p3.x, y: mid_y },
                        p3,
                    ]
                }
            }
            (FlowDirection::TopDown, true) => {
                back_lane += 1;
                let gutter_x = total_w - PADDING * 0.5 - (back_lane.saturating_sub(1) as f32) * 16.0;
                let p0 = Point2 {
                    x: src.x + src.width,
                    y: src.y + src.height * 0.5,
                };
                let p3 = Point2 {
                    x: dst.x + dst.width,
                    y: dst.y + dst.height * 0.5,
                };
                vec![
                    p0,
                    Point2 { x: gutter_x, y: p0.y },
                    Point2 { x: gutter_x, y: p3.y },
                    p3,
                ]
            }
            (FlowDirection::LeftRight, false) => {
                let p0 = Point2 {
                    x: src.x + src.width,
                    y: src.y + src.height * 0.5,
                };
                let p3 = Point2 {
                    x: dst.x,
                    y: dst.y + dst.height * 0.5,
                };
                if (p0.y - p3.y).abs() < 2.0 {
                    vec![p0, p3]
                } else {
                    let mid_x = (p0.x + p3.x) * 0.5;
                    vec![
                        p0,
                        Point2 { x: mid_x, y: p0.y },
                        Point2 { x: mid_x, y: p3.y },
                        p3,
                    ]
                }
            }
            (FlowDirection::LeftRight, true) => {
                back_lane += 1;
                let gutter_y = total_h - PADDING * 0.5 - (back_lane.saturating_sub(1) as f32) * 14.0;
                let p0 = Point2 {
                    x: src.x + src.width * 0.5,
                    y: src.y + src.height,
                };
                let p3 = Point2 {
                    x: dst.x + dst.width * 0.5,
                    y: dst.y + dst.height,
                };
                vec![
                    p0,
                    Point2 { x: p0.x, y: gutter_y },
                    Point2 { x: p3.x, y: gutter_y },
                    p3,
                ]
            }
        };

        let arrow_head = compute_arrow_head(&points);
        let label_pos = edge.label.as_ref().map(|_| midpoint_of_polyline(&points));

        laid_edges.push(LayoutEdge {
            from: edge.from.clone(),
            to: edge.to.clone(),
            label: edge.label.clone(),
            style: edge.style,
            is_back_edge: is_back,
            points,
            arrow_head,
            label_pos,
        });
    }

    LayoutGraph {
        width: total_w,
        height: total_h,
        nodes: placed,
        edges: laid_edges,
    }
}

fn find_back_edges(n: usize, adj: &[Vec<usize>]) -> HashSet<(usize, usize)> {
    let mut color = vec![0u8; n]; // 0 = unvisited, 1 = on stack, 2 = done
    let mut back = HashSet::new();

    fn dfs(
        u: usize,
        adj: &[Vec<usize>],
        color: &mut [u8],
        back: &mut HashSet<(usize, usize)>,
    ) {
        color[u] = 1;
        for &v in &adj[u] {
            if color[v] == 1 {
                back.insert((u, v));
            } else if color[v] == 0 {
                dfs(v, adj, color, back);
            }
        }
        color[u] = 2;
    }

    for i in 0..n {
        if color[i] == 0 {
            dfs(i, adj, &mut color, &mut back);
        }
    }
    back
}

fn compute_arrow_head(points: &[Point2]) -> [Point2; 3] {
    if points.len() < 2 {
        let p = points.first().copied().unwrap_or(Point2 { x: 0.0, y: 0.0 });
        return [p, p, p];
    }
    let tip = points[points.len() - 1];
    let prev = points[points.len() - 2];
    let dx = tip.x - prev.x;
    let dy = tip.y - prev.y;
    let len = dx.hypot(dy).max(0.001);
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let head_len = 8.5;
    let head_half_w = 4.2;
    let base_x = tip.x - ux * head_len;
    let base_y = tip.y - uy * head_len;

    [
        tip,
        Point2 {
            x: base_x + px * head_half_w,
            y: base_y + py * head_half_w,
        },
        Point2 {
            x: base_x - px * head_half_w,
            y: base_y - py * head_half_w,
        },
    ]
}

fn midpoint_of_polyline(points: &[Point2]) -> Point2 {
    if points.len() < 2 {
        return points.first().copied().unwrap_or(Point2 { x: 0.0, y: 0.0 });
    }
    let seg_lens: Vec<f32> = points
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .collect();
    let half = seg_lens.iter().sum::<f32>() * 0.5;
    let mut acc = 0.0;
    for (i, &len) in seg_lens.iter().enumerate() {
        if acc + len >= half {
            let t = if len > 0.001 {
                (half - acc) / len
            } else {
                0.5
            };
            let a = points[i];
            let b = points[i + 1];
            return Point2 {
                x: a.x + (b.x - a.x) * t,
                y: a.y + (b.y - a.y) * t,
            };
        }
        acc += len;
    }
    points[points.len() / 2]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::ast::sample_study_note;

    #[test]
    fn lays_out_cyclic_flowchart_without_panicking() {
        let note = sample_study_note();
        let diagram = note
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .find_map(|b| match b {
                crate::note::ast::NoteBlock::Diagram {
                    direction,
                    nodes,
                    edges,
                    ..
                } => Some((*direction, nodes, edges)),
                _ => None,
            })
            .expect("sample note has diagram");

        let graph = layout_diagram(diagram.1, diagram.2, diagram.0);
        assert_eq!(graph.nodes.len(), 5);
        assert_eq!(graph.edges.len(), 6);
        assert!(graph.width > 200.0 && graph.height > 200.0);
        assert!(graph.edges.iter().any(|e| e.is_back_edge));
    }

    #[test]
    fn supports_left_right_direction() {
        let nodes = vec![
            DiagramNode { id: "a".into(), label: "Input".into(), sublabel: None, shape: NodeShape::StartEnd },
            DiagramNode { id: "b".into(), label: "Process".into(), sublabel: None, shape: NodeShape::Process },
        ];
        let edges = vec![DiagramEdge { from: "a".into(), to: "b".into(), label: Some("data".into()), style: EdgeStyle::Solid }];
        let graph = layout_diagram(&nodes, &edges, FlowDirection::LeftRight);
        assert!(graph.nodes[1].x > graph.nodes[0].x);
    }
}

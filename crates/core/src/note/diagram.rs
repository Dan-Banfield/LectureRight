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
    pub label_width: f32,
    pub label_height: f32,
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

fn estimated_node_size(node: &DiagramNode) -> (f32, f32) {
    let text_width = |text: &str, char_width: f32| {
        text.lines()
            .map(|line| line.chars().count() as f32 * char_width)
            .fold(0.0, f32::max)
    };
    let label_w = text_width(&node.label, 7.6);
    let sub_w = node.sublabel.as_deref().map_or(0.0, |s| text_width(s, 6.4));
    let width = (label_w.max(sub_w) + 24.0).clamp(NODE_MIN_W, NODE_MAX_W);
    let line_count = |text: &str, char_width: f32| {
        text.split('\n')
            .map(|line| {
                (text_width(line, char_width) / (width - 24.0))
                    .ceil()
                    .max(1.0)
            })
            .sum::<f32>()
    };
    let text_height = line_count(&node.label, 7.6) * 15.0
        + node
            .sublabel
            .as_deref()
            .map_or(0.0, |s| line_count(s, 6.4) * 14.0 + 2.0);
    if node.shape == NodeShape::Decision {
        ((width - 8.0) / 0.6, (text_height + 12.0) / 0.4)
    } else {
        let min_h = if node.sublabel.is_some() {
            NODE_SUB_H
        } else {
            NODE_BASE_H
        };
        (width, (text_height + 16.0).max(min_h))
    }
}

pub fn layout_diagram(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    direction: FlowDirection,
) -> LayoutGraph {
    layout_with_labels(nodes, edges, direction, |s| s.chars().count() as f32 * 7.0)
}

pub fn layout_with_labels(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    direction: FlowDirection,
    measure: impl Fn(&str) -> f32,
) -> LayoutGraph {
    layout_with_sizes(nodes, edges, direction, estimated_node_size, |s| {
        ((measure(s) + 18.0).max(34.0), 20.0)
    })
}

/// Lay out the graph using the dimensions of the boxes and edge labels that
/// will actually be rendered, including their padding.
pub fn layout_with_sizes(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    direction: FlowDirection,
    measure_node: impl Fn(&DiagramNode) -> (f32, f32),
    measure_label: impl Fn(&str) -> (f32, f32),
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
        ) && u != v
        {
            adj[u].push(v);
            valid_edges.push((u, v, edge));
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

    let dims: Vec<(f32, f32)> = nodes.iter().map(measure_node).collect();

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

    // Leave a visible connector and arrowhead on either side of each pill.
    let min_gap = match direction {
        FlowDirection::TopDown => LAYER_GAP_Y,
        FlowDirection::LeftRight => LAYER_GAP_X,
    };
    let adjacent = |u: usize, v: usize| !back_edges.contains(&(u, v)) && layer[v] == layer[u] + 1;
    let mut lane_sizes = vec![0.0_f32; layers.len()];
    let mut lane_counts = vec![0; layers.len()];
    let label_sizes: Vec<_> = valid_edges
        .iter()
        .map(|&(u, v, edge)| {
            let (width, height) = edge.label.as_deref().map_or((0.0, 0.0), &measure_label);
            let extent = match direction {
                FlowDirection::TopDown => height,
                FlowDirection::LeftRight => width,
            };
            if adjacent(u, v) && edge.label.is_some() {
                lane_sizes[layer[u]] = lane_sizes[layer[u]].max(extent + 8.0);
                lane_counts[layer[u]] += 1;
            }
            (width, height)
        })
        .collect();
    let gaps: Vec<_> = lane_sizes
        .iter()
        .zip(lane_counts)
        .map(|(&size, count)| min_gap.max(size * count as f32 + 28.0))
        .collect();

    // On a fork, place each pill over its child. On a join, use the parent.
    // Reserve that space in the row without stretching the node itself.
    let mut slots: Vec<_> = dims
        .iter()
        .map(|&(w, h)| match direction {
            FlowDirection::TopDown => w,
            FlowDirection::LeftRight => h,
        })
        .collect();
    let branch_anchor = |u: usize, v: usize| {
        if !adjacent(u, v) {
            None
        } else if dag_adj[u].len() > 1 && parents[v].len() == 1 {
            Some(v)
        } else if parents[v].len() > 1 && dag_adj[u].len() == 1 {
            Some(u)
        } else {
            None
        }
    };
    for (&(u, v, _), &(width, height)) in valid_edges.iter().zip(&label_sizes) {
        if let Some(idx) = branch_anchor(u, v) {
            slots[idx] = slots[idx].max(match direction {
                FlowDirection::TopDown => width,
                FlowDirection::LeftRight => height,
            });
        }
    }

    let mut layer_ends = vec![0.0; layers.len()];
    let (mut total_w, mut total_h) = match direction {
        FlowDirection::TopDown => {
            let layer_widths: Vec<f32> = layers
                .iter()
                .map(|row| {
                    let sum: f32 = row.iter().map(|&i| slots[i]).sum();
                    sum + SIBLING_GAP_X * row.len().saturating_sub(1) as f32
                })
                .collect();
            let max_row_w = layer_widths.iter().copied().fold(0.0_f32, f32::max);
            let mut y = PADDING;
            for (l_idx, row) in layers.iter().enumerate() {
                let row_h = row.iter().map(|&i| dims[i].1).fold(NODE_BASE_H, f32::max);
                let mut x = PADDING + (max_row_w - layer_widths[l_idx]) * 0.5;
                for &idx in row {
                    let (w, h) = dims[idx];
                    placed[idx] = LayoutNode {
                        id: nodes[idx].id.clone(),
                        label: nodes[idx].label.clone(),
                        sublabel: nodes[idx].sublabel.clone(),
                        shape: nodes[idx].shape,
                        x: x + (slots[idx] - w) * 0.5,
                        y: y + (row_h - h) * 0.5,
                        width: w,
                        height: h,
                    };
                    x += slots[idx] + SIBLING_GAP_X;
                }
                layer_ends[l_idx] = y + row_h;
                y += row_h + gaps[l_idx];
            }
            let total_w = max_row_w + PADDING * 2.0;
            let total_h = (y - gaps[max_layer] + PADDING).max(120.0);
            (total_w, total_h)
        }
        FlowDirection::LeftRight => {
            let col_heights: Vec<f32> = layers
                .iter()
                .map(|col| {
                    let sum: f32 = col.iter().map(|&i| slots[i]).sum();
                    sum + SIBLING_GAP_Y * col.len().saturating_sub(1) as f32
                })
                .collect();
            let max_col_h = col_heights.iter().copied().fold(0.0_f32, f32::max);
            let mut x = PADDING;
            for (l_idx, col) in layers.iter().enumerate() {
                let col_w = col.iter().map(|&i| dims[i].0).fold(NODE_MIN_W, f32::max);
                let mut y = PADDING + (max_col_h - col_heights[l_idx]) * 0.5;
                for &idx in col {
                    let (w, h) = dims[idx];
                    placed[idx] = LayoutNode {
                        id: nodes[idx].id.clone(),
                        label: nodes[idx].label.clone(),
                        sublabel: nodes[idx].sublabel.clone(),
                        shape: nodes[idx].shape,
                        x: x + (col_w - w) * 0.5,
                        y: y + (slots[idx] - h) * 0.5,
                        width: w,
                        height: h,
                    };
                    y += slots[idx] + SIBLING_GAP_Y;
                }
                layer_ends[l_idx] = x + col_w;
                x += col_w + gaps[l_idx];
            }
            let total_w = (x - gaps[max_layer] + PADDING).max(240.0);
            let total_h = max_col_h + PADDING * 2.0;
            (total_w, total_h)
        }
    };

    // Route adjacent layers first so the outside gutters can be positioned
    // beyond both the nodes and all their edge labels.
    let mut left = 0.0_f32;
    let mut top = 0.0_f32;
    let mut laid_edges = Vec::with_capacity(valid_edges.len());
    let mut lanes: Vec<Vec<Vec<(f32, f32)>>> = vec![Vec::new(); layers.len()];
    let mut edge_order: Vec<_> = (0..valid_edges.len()).collect();
    edge_order.sort_by_key(|&i| {
        let (u, v, _) = valid_edges[i];
        !adjacent(u, v)
    });

    let gap_before = |idx: usize| {
        if layer[idx] == 0 {
            PADDING
        } else {
            layer_ends[layer[idx] - 1] + gaps[layer[idx] - 1]
        }
    };

    for i in edge_order {
        let (u, v, edge) = valid_edges[i];
        let (label_width, label_height) = label_sizes[i];
        let src = &placed[u];
        let dst = &placed[v];
        let is_back = back_edges.contains(&(u, v));
        let is_adjacent = adjacent(u, v);

        // Keep labels on their branch or the connecting segment. Reserve
        // another lane in the gap whenever two label rectangles would touch.
        let mut label_anchor = None;
        let mut mid = layer_ends[layer[u]] + gaps[layer[u]] * 0.5;
        if is_adjacent && edge.label.is_some() {
            let (cross, extent) = match direction {
                FlowDirection::TopDown => (
                    branch_anchor(u, v).map_or((src.center().x + dst.center().x) * 0.5, |idx| {
                        placed[idx].center().x
                    }),
                    label_width,
                ),
                FlowDirection::LeftRight => (
                    branch_anchor(u, v).map_or((src.center().y + dst.center().y) * 0.5, |idx| {
                        placed[idx].center().y
                    }),
                    label_height,
                ),
            };
            let interval = (cross - extent * 0.5, cross + extent * 0.5);
            let layer_lanes = &mut lanes[layer[u]];
            let lane = layer_lanes
                .iter()
                .position(|occupied| {
                    occupied
                        .iter()
                        .all(|&(a, b)| interval.1 + 8.0 <= a || interval.0 >= b + 8.0)
                })
                .unwrap_or_else(|| {
                    layer_lanes.push(Vec::new());
                    layer_lanes.len() - 1
                });
            layer_lanes[lane].push(interval);
            let size = lane_sizes[layer[u]];
            mid = layer_ends[layer[u]] + 14.0 + (lane as f32 + 0.5) * size;
            label_anchor = Some(match direction {
                FlowDirection::TopDown => Point2 { x: cross, y: mid },
                FlowDirection::LeftRight => Point2 { x: mid, y: cross },
            });
        }

        let points = match (direction, is_adjacent) {
            (FlowDirection::TopDown, true) => {
                let p0 = Point2 {
                    x: src.center().x,
                    y: src.y + src.height,
                };
                let p3 = Point2 {
                    x: dst.center().x,
                    y: dst.y,
                };
                if (p0.x - p3.x).abs() < 2.0 {
                    vec![p0, p3]
                } else {
                    vec![
                        p0,
                        Point2 { x: p0.x, y: mid },
                        Point2 { x: p3.x, y: mid },
                        p3,
                    ]
                }
            }
            (FlowDirection::LeftRight, true) => {
                let p0 = Point2 {
                    x: src.x + src.width,
                    y: src.center().y,
                };
                let p3 = Point2 {
                    x: dst.x,
                    y: dst.center().y,
                };
                if (p0.y - p3.y).abs() < 2.0 {
                    vec![p0, p3]
                } else {
                    vec![
                        p0,
                        Point2 { x: mid, y: p0.y },
                        Point2 { x: mid, y: p3.y },
                        p3,
                    ]
                }
            }
            (FlowDirection::TopDown, false) => {
                let gutter = total_w + label_width.max(20.0) * 0.5;
                total_w = gutter + label_width.max(20.0) * 0.5 + PADDING;
                // Simple feedback loops can connect directly to the outside
                // of the nodes. Otherwise leave through the layer gaps to
                // avoid crossing intervening nodes.
                let outside = is_back
                    && [u, v]
                        .iter()
                        .all(|&idx| layers[layer[idx]].last() == Some(&idx));
                let points = if outside {
                    let p0 = Point2 {
                        x: src.x + src.width,
                        y: src.center().y,
                    };
                    let p3 = Point2 {
                        x: dst.x + dst.width,
                        y: dst.center().y,
                    };
                    vec![
                        p0,
                        Point2 { x: gutter, y: p0.y },
                        Point2 { x: gutter, y: p3.y },
                        p3,
                    ]
                } else {
                    let p0 = Point2 {
                        x: src.center().x,
                        y: src.y + src.height,
                    };
                    let p3 = Point2 {
                        x: dst.center().x,
                        y: dst.y,
                    };
                    let y0 = layer_ends[layer[u]] + 10.0;
                    let y1 = gap_before(v) - 10.0;
                    vec![
                        p0,
                        Point2 { x: p0.x, y: y0 },
                        Point2 { x: gutter, y: y0 },
                        Point2 { x: gutter, y: y1 },
                        Point2 { x: p3.x, y: y1 },
                        p3,
                    ]
                };
                let middle = points.len() / 2;
                label_anchor = Some(midpoint_of_polyline(&points[middle - 1..middle + 1]));
                points
            }
            (FlowDirection::LeftRight, false) => {
                let gutter = total_h + label_height.max(20.0) * 0.5;
                total_h = gutter + label_height.max(20.0) * 0.5 + PADDING;
                let outside = is_back
                    && [u, v]
                        .iter()
                        .all(|&idx| layers[layer[idx]].last() == Some(&idx));
                let points = if outside {
                    let p0 = Point2 {
                        x: src.center().x,
                        y: src.y + src.height,
                    };
                    let p3 = Point2 {
                        x: dst.center().x,
                        y: dst.y + dst.height,
                    };
                    vec![
                        p0,
                        Point2 { x: p0.x, y: gutter },
                        Point2 { x: p3.x, y: gutter },
                        p3,
                    ]
                } else {
                    let p0 = Point2 {
                        x: src.x + src.width,
                        y: src.center().y,
                    };
                    let p3 = Point2 {
                        x: dst.x,
                        y: dst.center().y,
                    };
                    let x0 = layer_ends[layer[u]] + 10.0;
                    let x1 = gap_before(v) - 10.0;
                    vec![
                        p0,
                        Point2 { x: x0, y: p0.y },
                        Point2 { x: x0, y: gutter },
                        Point2 { x: x1, y: gutter },
                        Point2 { x: x1, y: p3.y },
                        p3,
                    ]
                };
                let middle = points.len() / 2;
                label_anchor = Some(midpoint_of_polyline(&points[middle - 1..middle + 1]));
                points
            }
        };

        let arrow_head = compute_arrow_head(&points);
        let label_pos = edge.label.as_ref().and(label_anchor);
        if let Some(pos) = label_pos {
            left = left.min(pos.x - label_width * 0.5 - PADDING);
            top = top.min(pos.y - label_height * 0.5 - PADDING);
            total_w = total_w.max(pos.x + label_width * 0.5 + PADDING);
            total_h = total_h.max(pos.y + label_height * 0.5 + PADDING);
        }

        laid_edges.push((
            i,
            LayoutEdge {
                from: edge.from.clone(),
                to: edge.to.clone(),
                label: edge.label.clone(),
                style: edge.style,
                is_back_edge: is_back,
                points,
                arrow_head,
                label_width,
                label_height,
                label_pos,
            },
        ));
    }
    laid_edges.sort_by_key(|(i, _)| *i);
    let mut laid_edges: Vec<_> = laid_edges.into_iter().map(|(_, edge)| edge).collect();

    if left < 0.0 || top < 0.0 {
        for node in &mut placed {
            node.x -= left;
            node.y -= top;
        }
        for edge in &mut laid_edges {
            for point in edge
                .points
                .iter_mut()
                .chain(&mut edge.arrow_head)
                .chain(&mut edge.label_pos)
            {
                point.x -= left;
                point.y -= top;
            }
        }
    }
    LayoutGraph {
        width: total_w - left,
        height: total_h - top,
        nodes: placed,
        edges: laid_edges,
    }
}

fn find_back_edges(n: usize, adj: &[Vec<usize>]) -> HashSet<(usize, usize)> {
    let mut color = vec![0u8; n]; // 0 = unvisited, 1 = on stack, 2 = done
    let mut back = HashSet::new();

    fn dfs(u: usize, adj: &[Vec<usize>], color: &mut [u8], back: &mut HashSet<(usize, usize)>) {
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
            let t = if len > 0.001 { (half - acc) / len } else { 0.5 };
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
    fn fork_and_join_labels_stay_on_separate_branches() {
        let nodes = [
            "Web App Operations",
            "Framework Mechanisms",
            "Developer Decisions",
        ]
        .map(|name| DiagramNode {
            id: name.into(),
            label: name.into(),
            sublabel: None,
            shape: if name == "Developer Decisions" {
                NodeShape::Decision
            } else {
                NodeShape::Process
            },
        });
        for join in [false, true] {
            let edges =
                [(1, "Automated plumbing"), (2, "Requires active thinking")].map(|(i, label)| {
                    let (from, to) = if join { (i, 0) } else { (0, i) };
                    DiagramEdge {
                        from: nodes[from].id.clone(),
                        to: nodes[to].id.clone(),
                        label: Some(label.into()),
                        style: EdgeStyle::Solid,
                    }
                });
            for direction in [FlowDirection::TopDown, FlowDirection::LeftRight] {
                let graph =
                    layout_with_labels(&nodes, &edges, direction, |s| s.len() as f32 * 10.0);
                let a = &graph.edges[0];
                let b = &graph.edges[1];
                let p = a.label_pos.unwrap();
                let q = b.label_pos.unwrap();
                assert!(
                    (p.x - q.x).abs() >= (a.label_width + b.label_width) / 2.0 + 8.0
                        || (p.y - q.y).abs() >= 28.0
                );
                for edge in &graph.edges {
                    let pos = edge.label_pos.unwrap();
                    assert!(pos.x >= edge.label_width / 2.0);
                    assert!(pos.x + edge.label_width / 2.0 <= graph.width);
                }
            }
        }
    }

    #[test]
    fn architecture_labels_fit_outside_nodes_in_both_directions() {
        let nodes = [
            "Client / Browser",
            "Web Framework",
            "Application Logic",
            "Database",
        ]
        .map(|name| DiagramNode {
            id: name.into(),
            label: name.into(),
            sublabel: Some("Layer".into()),
            shape: NodeShape::Process,
        });
        let edges = [
            (0, 1, "HTTP Request"),
            (1, 2, "Dispatches handler"),
            (2, 3, "Queries / calls"),
            (1, 0, "HTTP Response"),
            (2, 1, "Output"),
            (3, 2, "Data"),
        ]
        .map(|(from, to, label)| DiagramEdge {
            from: nodes[from].id.clone(),
            to: nodes[to].id.clone(),
            label: Some(label.into()),
            style: EdgeStyle::Solid,
        });
        for direction in [FlowDirection::LeftRight, FlowDirection::TopDown] {
            let graph = layout_diagram(&nodes, &edges, direction);
            assert_eq!(graph.edges.len(), edges.len());
            for edge in &graph.edges {
                let pos = edge.label_pos.unwrap();
                let left = pos.x - edge.label_width / 2.0;
                let right = left + edge.label_width;
                assert!(left >= 0.0 && right <= graph.width);
                assert!(pos.y >= 10.0 && pos.y + 10.0 <= graph.height);
                for node in &graph.nodes {
                    assert!(
                        right < node.x
                            || left > node.x + node.width
                            || pos.y + 10.0 < node.y
                            || pos.y - 10.0 > node.y + node.height,
                        "{direction:?}: {:?} overlaps {}",
                        edge.label,
                        node.label
                    );
                }
            }
        }
    }

    #[test]
    fn measured_boxes_and_multiline_edge_labels_stay_separate() {
        let nodes = ["a", "b", "c", "d", "e"].map(|id| DiagramNode {
            id: id.into(),
            label: id.into(),
            sublabel: Some("Multiple lines of detail".into()),
            shape: NodeShape::Process,
        });
        let edges = [
            (0, 2),
            (0, 3),
            (1, 2),
            (1, 3),
            (0, 2),
            (2, 4),
            (3, 4),
            (0, 4),
            (4, 0),
        ]
        .map(|(from, to)| DiagramEdge {
            from: nodes[from].id.clone(),
            to: nodes[to].id.clone(),
            label: Some("Long edge label that takes multiple lines".into()),
            style: EdgeStyle::Solid,
        });
        for direction in [FlowDirection::TopDown, FlowDirection::LeftRight] {
            let graph = layout_with_sizes(
                &nodes,
                &edges,
                direction,
                |node| {
                    if node.id == "c" {
                        (330.0, 190.0)
                    } else {
                        (180.0, 90.0)
                    }
                },
                |_| (220.0, 64.0),
            );
            assert_eq!(
                (graph.nodes[2].width, graph.nodes[2].height),
                (330.0, 190.0)
            );
            let mut boxes: Vec<_> = graph
                .nodes
                .iter()
                .map(|n| (n.x, n.y, n.width, n.height))
                .collect();
            for edge in &graph.edges {
                assert_eq!(edge.label_height, 64.0);
                let pos = edge.label_pos.unwrap();
                boxes.push((
                    pos.x - edge.label_width / 2.0,
                    pos.y - edge.label_height / 2.0,
                    edge.label_width,
                    edge.label_height,
                ));
            }
            for (i, &(x, y, w, h)) in boxes.iter().enumerate() {
                assert!(x >= 0.0 && y >= 0.0 && x + w <= graph.width && y + h <= graph.height);
                for &(ox, oy, ow, oh) in &boxes[..i] {
                    assert!(
                        x + w <= ox || ox + ow <= x || y + h <= oy || oy + oh <= y,
                        "{direction:?}: boxes {:?} and {:?} overlap",
                        (x, y, w, h),
                        (ox, oy, ow, oh)
                    );
                }
            }
        }
    }

    #[test]
    fn supports_left_right_direction() {
        let nodes = vec![
            DiagramNode {
                id: "a".into(),
                label: "Input".into(),
                sublabel: None,
                shape: NodeShape::StartEnd,
            },
            DiagramNode {
                id: "b".into(),
                label: "Process".into(),
                sublabel: None,
                shape: NodeShape::Process,
            },
        ];
        let edges = vec![DiagramEdge {
            from: "a".into(),
            to: "b".into(),
            label: Some("data".into()),
            style: EdgeStyle::Solid,
        }];
        let graph = layout_diagram(&nodes, &edges, FlowDirection::LeftRight);
        assert!(graph.nodes[1].x > graph.nodes[0].x);
    }
}

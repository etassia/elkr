//! Edge routing and label placement: elkrb's per-edge orthogonal
//! routing and the label pass, plus the DIM 0.2 formations EXPRESS-G
//! needs: self-loop routes, parallel-edge separation, shape-aware
//! anchors and per-label placement.
//!
//! An edge whose `edge.routing` option is `orthogonal` routes through
//! two bends at the horizontal midpoint — elkrb's
//! `add_orthogonal_bend_points`. The labels an edge carries then take
//! their positions on the route: each label centers on the path's
//! arc-length midpoint and stacks above the line — elkrb's
//! `place_edge_labels` with CENTER placement. A label that carries a
//! DIM 0.2 `placement`/`side`/`offset` is placed along the route as
//! specified instead.

use crate::elk::{EdgeSection, ElkEdge, ElkLabel, LabelPlacement, LabelSide, Point};
use std::collections::BTreeMap;

/// Gap between the centre lines of parallel edges that join the same
/// pair of nodes.
pub const PARALLEL_EDGE_SPACING: f64 = 8.0;
/// How far a self-loop reaches out from the node's right side.
pub const LOOP_EXTENT: f64 = 24.0;
/// Extra reach for each further self-loop on the same node.
pub const LOOP_SPACING: f64 = 12.0;
/// The DIM 0.2 `offset` default: a positioned label sits at its side
/// anchor. (The legacy CENTER placement keeps elkrb's 5-unit lift.)
pub const DEFAULT_LABEL_OFFSET: f64 = 0.0;
/// elkrb's CENTER lift for a label without placement fields.
const LEGACY_CENTER_GAP: f64 = 5.0;
/// The corner radius of a `rounded` node, capped at half its smaller
/// side. Shared with renderers so anchors land on the drawn outline.
pub const ROUNDED_RADIUS: f64 = 8.0;
/// The margin parallel-edge offsets keep from a node's side corners.
pub const SIDE_MARGIN: f64 = 4.0;

/// The two bends of elkrb's orthogonal route: out horizontally to the
/// midpoint, then vertically to the target's line.
pub fn orthogonal_bends(start: Point, end: Point) -> Vec<Point> {
    let mid_x = (start.x + end.x) / 2.0;
    vec![
        Point {
            x: mid_x,
            y: start.y,
        },
        Point { x: mid_x, y: end.y },
    ]
}

/// elkrb's `calculate_edge_center`: the point at half the total path
/// length, interpolated on the segment that reaches it.
pub fn path_center(start: &Point, bends: &[Point], end: &Point) -> Point {
    let points: Vec<Point> = std::iter::once(*start)
        .chain(bends.iter().copied())
        .chain(std::iter::once(*end))
        .collect();
    let mut lengths = Vec::with_capacity(points.len() - 1);
    let mut total = 0.0;
    for pair in points.windows(2) {
        let length = ((pair[1].x - pair[0].x).powi(2) + (pair[1].y - pair[0].y).powi(2)).sqrt();
        lengths.push(length);
        total += length;
    }
    let target = total / 2.0;
    let mut walked = 0.0;
    for (i, length) in lengths.iter().enumerate() {
        if walked + length >= target {
            let ratio = (target - walked) / length;
            let (p1, p2) = (&points[i], &points[i + 1]);
            return Point {
                x: p1.x + ratio * (p2.x - p1.x),
                y: p1.y + ratio * (p2.y - p1.y),
            };
        }
        walked += length;
    }
    points[points.len() / 2]
}

/// The route of an edge as one polyline: every section's start, bends
/// and end in order.
pub fn route_points(edge: &ElkEdge) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for section in &edge.sections {
        if points.is_empty() || points.last().copied() != Some(section.start_point) {
            points.push(section.start_point);
        }
        points.extend(section.bend_points.iter().copied());
        points.push(section.end_point);
    }
    points
}

/// The total length of a polyline.
pub fn polyline_length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].x - pair[0].x;
            let dy = pair[1].y - pair[0].y;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

/// The point and unit tangent at arc-length `distance` along a
/// polyline. Distances outside the route clamp to its endpoints.
pub fn point_at(points: &[Point], distance: f64) -> (Point, (f64, f64)) {
    let Some(first) = points.first().copied() else {
        return (Point { x: 0.0, y: 0.0 }, (1.0, 0.0));
    };
    if points.len() == 1 {
        return (first, (1.0, 0.0));
    }
    let total = polyline_length(points);
    if total <= 0.0 || distance <= 0.0 {
        return (first, segment_tangent(points, true));
    }
    if distance >= total {
        let last = points[points.len() - 1];
        return (last, segment_tangent(points, false));
    }
    let mut walked = 0.0;
    for pair in points.windows(2) {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 0.0 {
            continue;
        }
        if walked + length >= distance {
            let ratio = (distance - walked) / length;
            let point = Point {
                x: pair[0].x + ratio * dx,
                y: pair[0].y + ratio * dy,
            };
            return (point, (dx / length, dy / length));
        }
        walked += length;
    }
    let last = points[points.len() - 1];
    (last, segment_tangent(points, false))
}

/// The unit tangent of the first (or last) segment with non-zero length.
fn segment_tangent(points: &[Point], from_source: bool) -> (f64, f64) {
    let mut pairs: Vec<(&Point, &Point)> = points.windows(2).map(|w| (&w[0], &w[1])).collect();
    if !from_source {
        pairs.reverse();
    }
    for (a, b) in pairs {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            return (dx / length, dy / length);
        }
    }
    (1.0, 0.0)
}

/// elkrb's CENTER placement: each label centers on the path and
/// stacks above the line, one label height apart. A label that names a
/// DIM 0.2 placement, side or offset is placed along the route
/// instead; labels sharing the same placement and side stack outward
/// from the route in label order.
pub fn place_labels(edge: &mut ElkEdge) {
    let Some(first) = edge.sections.first().cloned() else {
        return;
    };
    if edge.labels.is_empty() {
        return;
    }
    let points = route_points(edge);
    let total = polyline_length(&points);
    let mut stacks: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut placed: Vec<(f64, f64)> = Vec::with_capacity(edge.labels.len());
    for (index, label) in edge.labels.iter().enumerate() {
        let has_spec = label.placement.is_some() || label.side.is_some() || label.offset.is_some();
        if !has_spec {
            // elkrb's CENTER placement, byte-for-byte as 0.1 rendered it:
            // center on the first section's midpoint, stack above the
            // source anchor's y.
            let center = path_center(&first.start_point, &first.bend_points, &first.end_point);
            let height = label.height.unwrap_or(0.0);
            placed.push((
                center.x,
                first.start_point.y - height - LEGACY_CENTER_GAP + index as f64 * (height + 2.0),
            ));
            continue;
        }
        let placement = label.placement.unwrap_or(LabelPlacement::Middle);
        let side = label.side.unwrap_or(LabelSide::Above);
        let key = (placement.to_string(), format!("{side:?}"));
        let stacked = *stacks.get(&key).unwrap_or(&0.0);
        let base_gap = label.offset.unwrap_or(DEFAULT_LABEL_OFFSET);
        let near = base_gap + stacked;
        let thickness = match side {
            LabelSide::Above | LabelSide::Below => label.height.unwrap_or(0.0) + 2.0,
            LabelSide::Left | LabelSide::Right => label.width.unwrap_or(0.0) + 2.0,
        };
        stacks.insert(key, stacked + thickness);
        placed.push(place_spec_label(
            &points, total, label, placement, side, base_gap, near,
        ));
    }
    for (label, (x, y)) in edge.labels.iter_mut().zip(placed) {
        label.x = Some(x);
        label.y = Some(y);
    }
}

/// (center x, top y) of a label that names its placement and side.
/// `base_gap` is the label's own gap from the route, and `near` the
/// distance from the route to the label box's near edge (its own gap
/// plus the stacked-outward thickness of earlier labels on the same
/// placement and side).
#[allow(clippy::too_many_arguments)]
fn place_spec_label(
    points: &[Point],
    total: f64,
    label: &ElkLabel,
    placement: LabelPlacement,
    side: LabelSide,
    base_gap: f64,
    near: f64,
) -> (f64, f64) {
    let width = label.width.unwrap_or(0.0);
    let height = label.height.unwrap_or(0.0);
    let point = match placement {
        LabelPlacement::Source => {
            let tangent = segment_tangent(points, true);
            let half_extent = (tangent.0.abs() * width + tangent.1.abs() * height) / 2.0;
            let distance = (base_gap + half_extent).clamp(0.0, total / 2.0);
            point_at(points, distance).0
        }
        LabelPlacement::Target => {
            let tangent = segment_tangent(points, false);
            let half_extent = (tangent.0.abs() * width + tangent.1.abs() * height) / 2.0;
            let distance = (base_gap + half_extent).clamp(0.0, total / 2.0);
            point_at(points, (total - distance).max(0.0)).0
        }
        LabelPlacement::Middle => point_at(points, total / 2.0).0,
        LabelPlacement::Fraction(t) => point_at(points, t.clamp(0.0, 1.0) * total).0,
    };
    match side {
        LabelSide::Above => (point.x, point.y - near - height),
        LabelSide::Below => (point.x, point.y + near),
        LabelSide::Left => (point.x - near - width / 2.0, point.y - height / 2.0),
        LabelSide::Right => (point.x + near + width / 2.0, point.y - height / 2.0),
    }
}

/// Whether the edge asked for the orthogonal route.
pub fn orthogonal(edge: &ElkEdge) -> bool {
    edge.layout_options.get("edge.routing").map(String::as_str) == Some("orthogonal")
}

/// Project a point onto a node's drawn outline for the shape kind:
/// `ellipse` scales the point onto the ellipse through the centre,
/// `rounded` projects a point in a corner square onto the corner arc,
/// and `rect` (or an absent/unknown shape) leaves it where it is.
/// Coordinates are absolute; the node box is `(x, y, w, h)`.
pub fn clip_to_shape(
    shape: Option<&str>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    px: f64,
    py: f64,
) -> Point {
    if w <= 0.0 || h <= 0.0 {
        return Point { x: px, y: py };
    }
    match shape {
        Some(crate::elk::SHAPE_ELLIPSE) => {
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            let rx = w / 2.0;
            let ry = h / 2.0;
            let dx = (px - cx) / rx;
            let dy = (py - cy) / ry;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance <= f64::EPSILON {
                return Point { x: cx, y: cy };
            }
            let scale = 1.0 / distance;
            Point {
                x: cx + (px - cx) * scale,
                y: cy + (py - cy) * scale,
            }
        }
        Some(crate::elk::SHAPE_ROUNDED) => {
            let r = ROUNDED_RADIUS.min(w / 2.0).min(h / 2.0);
            if r <= 0.0 {
                return Point { x: px, y: py };
            }
            let near_left = px < x + r;
            let near_right = px > x + w - r;
            let near_top = py < y + r;
            let near_bottom = py > y + h - r;
            if !((near_left || near_right) && (near_top || near_bottom)) {
                return Point { x: px, y: py };
            }
            let cx = if near_left { x + r } else { x + w - r };
            let cy = if near_top { y + r } else { y + h - r };
            let dx = px - cx;
            let dy = py - cy;
            let length = (dx * dx + dy * dy).sqrt();
            if length <= r || length <= f64::EPSILON {
                return Point { x: px, y: py };
            }
            Point {
                x: cx + dx * r / length,
                y: cy + dy * r / length,
            }
        }
        _ => Point { x: px, y: py },
    }
}

/// Perpendicular offsets that separate edges connecting the same
/// unordered pair of nodes. `pairs[i]` is `Some((source_index,
/// target_index))` for edge `i` (None when the edge is unresolved); a
/// self-pair keeps offset 0.0. Edges in a group are spaced
/// `PARALLEL_EDGE_SPACING` apart, centred on the unshifted route, in
/// edge order.
pub fn parallel_offsets(pairs: &[Option<(usize, usize)>]) -> Vec<f64> {
    let mut offsets = vec![0.0; pairs.len()];
    let mut groups: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, pair) in pairs.iter().enumerate() {
        if let Some((source, target)) = pair {
            if source != target {
                let key = if source < target {
                    (*source, *target)
                } else {
                    (*target, *source)
                };
                groups.entry(key).or_default().push(index);
            }
        }
    }
    for members in groups.values() {
        let count = members.len();
        if count < 2 {
            continue;
        }
        for (rank, &index) in members.iter().enumerate() {
            offsets[index] = (rank as f64 - (count - 1) as f64 / 2.0) * PARALLEL_EDGE_SPACING;
        }
    }
    offsets
}

/// The routed self-loop section of an edge from a node back to itself:
/// the route leaves the node's right side at a quarter of its height,
/// runs out `LOOP_EXTENT` (plus `LOOP_SPACING` per further loop on the
/// same node) and re-enters the right side at three quarters.
/// `index` counts earlier self-loops on the same node; the attach
/// points are clipped to the node's shape.
#[allow(clippy::too_many_arguments)]
pub fn self_loop_section(
    edge_id: &str,
    node_id: &str,
    shape: Option<&str>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    index: usize,
) -> EdgeSection {
    let extent = LOOP_EXTENT + index as f64 * LOOP_SPACING;
    let start = clip_to_shape(shape, x, y, w, h, x + w, y + h * 0.25);
    let end = clip_to_shape(shape, x, y, w, h, x + w, y + h * 0.75);
    let bend_x = x + w + extent;
    EdgeSection {
        id: format!("{edge_id}_section"),
        start_point: start,
        end_point: end,
        bend_points: vec![
            Point {
                x: bend_x,
                y: start.y,
            },
            Point {
                x: bend_x,
                y: end.y,
            },
        ],
        incoming_shape: Some(node_id.to_string()),
        outgoing_shape: Some(node_id.to_string()),
    }
}

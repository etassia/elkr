//! The routing and label tests: orthogonal bends, path centers, and
//! the label pass.

use elkr::elk::{ElkEdge, ElkGraph, ElkLabel, ElkNode, LabelPlacement, LabelSide};
use elkr::layout;

fn node(id: &str, w: f64, h: f64) -> ElkNode {
    ElkNode {
        id: id.to_string(),
        x: None,
        y: None,
        width: Some(w),
        height: Some(h),
        children: Vec::new(),
        labels: Vec::new(),
        ports: Vec::new(),
        shape: None,
    }
}

fn edge(id: &str, src: &str, tgt: &str) -> ElkEdge {
    ElkEdge {
        id: id.to_string(),
        sources: vec![src.to_string()],
        targets: vec![tgt.to_string()],
        sections: Vec::new(),
        labels: Vec::new(),
        layout_options: Default::default(),
    }
}

fn layered(nodes: Vec<ElkNode>, edges: Vec<ElkEdge>) -> ElkGraph {
    let mut g = ElkGraph {
        id: "root".to_string(),
        children: nodes,
        edges,
        layout_options: Default::default(),
    };
    g.layout_options.insert("elk.algorithm", "layered");
    g
}

#[test]
fn the_orthogonal_option_bends_at_the_midpoint() {
    // layered computes its own coordinates: a's east anchor to b's
    // west anchor, with the two bends at the horizontal midpoint
    let a = node("a", 40.0, 40.0);
    let b = node("b", 40.0, 60.0);
    let mut e = edge("ab", "a", "b");
    e.layout_options.insert("edge.routing", "orthogonal");
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let mid_x = ((x_of(&g, "a") + 40.0) + x_of(&g, "b")) / 2.0;
    let s = &g.edges[0].sections[0];
    assert_eq!(s.bend_points.len(), 2);
    assert_eq!(s.bend_points[0].x, mid_x);
    assert_eq!(s.bend_points[0].y, y_of(&g, "a") + 20.0);
    assert_eq!(s.bend_points[1].x, mid_x);
    assert_eq!(s.bend_points[1].y, y_of(&g, "b") + 30.0);
}

#[test]
fn plain_edges_route_straight() {
    let a = node("a", 40.0, 40.0);
    let b = node("b", 40.0, 60.0);
    let mut g = layered(vec![a, b], vec![edge("ab", "a", "b")]);
    layout::run("layered", &mut g).unwrap();
    assert!(g.edges[0].sections[0].bend_points.is_empty());
}

#[test]
fn labels_take_their_route_positions() {
    let a = node("a", 40.0, 40.0);
    let b = node("b", 40.0, 60.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![elkr::elk::ElkLabel {
        text: "owns".to_string(),
        x: None,
        y: None,
        width: Some(30.0),
        height: Some(14.0),
        ..Default::default()
    }];
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let label = &g.edges[0].labels[0];
    let x = label.x.expect("the label has no x");
    let y = label.y.expect("the label has no y");
    // the path midpoint sits between the two anchors
    assert!(x > x_of(&g, "a") + 40.0);
    assert!(x < x_of(&g, "b"));
    // elkrb's CENTER placement lifts the label above the anchor line
    // (the anchor rides a's vertical center)
    assert!(y < y_of(&g, "a") + 20.0);
}

#[test]
fn two_labels_stack_without_colliding() {
    let a = node("a", 40.0, 40.0);
    let b = node("b", 40.0, 60.0);
    let label = || elkr::elk::ElkLabel {
        text: "owns".to_string(),
        x: None,
        y: None,
        width: Some(30.0),
        height: Some(14.0),
        ..Default::default()
    };
    let mut e = edge("ab", "a", "b");
    e.labels = vec![label(), label()];
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let labels = &g.edges[0].labels;
    // the stack climbs away from the line: index 0 sits highest
    assert!(
        labels[0].y.unwrap() < labels[1].y.unwrap(),
        "the stack did not climb"
    );
    assert_eq!(
        labels[1].y.unwrap() - labels[0].y.unwrap(),
        14.0 + 2.0,
        "the stack is one label height plus the gap apart"
    );
}

fn label(
    text: &str,
    width: f64,
    height: f64,
    placement: Option<LabelPlacement>,
    side: Option<LabelSide>,
) -> ElkLabel {
    ElkLabel {
        text: text.to_string(),
        width: Some(width),
        height: Some(height),
        placement,
        side,
        ..Default::default()
    }
}

#[test]
fn source_labels_above_and_below_do_not_overlap() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![
        label(
            "role S[0:1]",
            80.0,
            18.0,
            Some(LabelPlacement::Source),
            Some(LabelSide::Above),
        ),
        label(
            "(INV) names",
            80.0,
            18.0,
            Some(LabelPlacement::Source),
            Some(LabelSide::Below),
        ),
    ];
    let mut g = layered(vec![a, b], vec![e]);
    // long enough for two 80-unit labels to clear both node boundaries
    g.layout_options
        .insert("elk.layered.spacing.nodeNodeBetweenLayers", "200");
    layout::run("layered", &mut g).unwrap();
    let labels = &g.edges[0].labels;
    let box_of = |l: &ElkLabel| {
        let (cx, top) = (l.x.unwrap(), l.y.unwrap());
        (cx - 40.0, top, cx + 40.0, top + 18.0)
    };
    let above = box_of(&labels[0]);
    let below = box_of(&labels[1]);
    assert!(
        above.3 <= below.1 || below.3 <= above.1,
        "labels overlap: {above:?} vs {below:?}"
    );
    let line_x0 = x_of(&g, "a") + 60.0;
    let line_y = y_of(&g, "a") + 20.0;
    // both sit just past the source anchor, on opposite sides of the line
    assert!(
        above.0 >= line_x0,
        "above starts before the anchor: {above:?}"
    );
    assert!(above.3 <= line_y, "above crosses the line: {above:?}");
    assert!(below.1 >= line_y, "below crosses the line: {below:?}");
}

#[test]
fn target_labels_sit_near_the_target_end() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![label(
        "to_b",
        40.0,
        16.0,
        Some(LabelPlacement::Target),
        Some(LabelSide::Above),
    )];
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let start_x = x_of(&g, "a") + 60.0;
    let end_x = x_of(&g, "b");
    let label = &g.edges[0].labels[0];
    // the label's trailing edge sits one gap before the target anchor
    assert!(
        (label.x.unwrap() + 20.0 - end_x).abs() < 1e-9,
        "{:?}",
        label.x
    );
    assert!(label.x.unwrap() > (start_x + end_x) / 2.0);
    assert!(label.y.unwrap() < y_of(&g, "a") + 20.0);
}

#[test]
fn labels_on_vertical_routes_stay_near_the_route() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![
        label(
            "mid",
            40.0,
            16.0,
            Some(LabelPlacement::Middle),
            Some(LabelSide::Right),
        ),
        label(
            "end",
            40.0,
            16.0,
            Some(LabelPlacement::Target),
            Some(LabelSide::Left),
        ),
    ];
    let mut g = layered(vec![a, b], vec![e]);
    g.layout_options.insert("elk.direction", "DOWN");
    layout::run("layered", &mut g).unwrap();
    let start_y = y_of(&g, "a") + 40.0;
    let end_y = y_of(&g, "b");
    let route_x = x_of(&g, "a") + 30.0;
    let labels = &g.edges[0].labels;
    // middle: vertically centred on the route's midpoint, right of the line
    let mid = &labels[0];
    assert!((mid.x.unwrap() - (route_x + 20.0)).abs() < 1e-9);
    assert!((mid.y.unwrap() + 8.0 - (start_y + end_y) / 2.0).abs() < 1e-9);
    // target: near the target end, left of the line; not at the source's y
    let end = &labels[1];
    assert!(
        end.y.unwrap() > start_y + 20.0,
        "label drifted back to the source y: {:?}",
        end.y
    );
    assert!((end.x.unwrap() + 20.0 - route_x).abs() < 1e-9);
}

#[test]
fn fraction_placement_interpolates_along_the_route() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![label(
        "quarter",
        20.0,
        16.0,
        Some(LabelPlacement::Fraction(0.25)),
        Some(LabelSide::Below),
    )];
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let start_x = x_of(&g, "a") + 60.0;
    let line_y = y_of(&g, "a") + 20.0;
    let label = &g.edges[0].labels[0];
    assert!(
        (label.x.unwrap() - (start_x + 15.0)).abs() < 1e-9,
        "{:?}",
        label.x
    );
    assert!((label.y.unwrap() - line_y).abs() < 1e-9, "{:?}", label.y);
}

#[test]
fn same_side_labels_stack_outward_without_overlap() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut e = edge("ab", "a", "b");
    e.labels = vec![
        label(
            "S[0:?]",
            40.0,
            16.0,
            Some(LabelPlacement::Source),
            Some(LabelSide::Above),
        ),
        label(
            "(INV) S[0:?]",
            40.0,
            16.0,
            Some(LabelPlacement::Source),
            Some(LabelSide::Above),
        ),
    ];
    let mut g = layered(vec![a, b], vec![e]);
    layout::run("layered", &mut g).unwrap();
    let labels = &g.edges[0].labels;
    assert_eq!(labels[0].x, labels[1].x);
    // the second label is stacked outward: its bottom clears the first's top by 2
    assert!(labels[1].y.unwrap() < labels[0].y.unwrap());
    assert!(
        (labels[0].y.unwrap() - (labels[1].y.unwrap() + 16.0) - 2.0).abs() < 1e-9,
        "{:?} vs {:?}",
        labels[0].y,
        labels[1].y
    );
}

#[test]
fn label_placement_options_round_trip_through_elk_json() {
    let label: ElkLabel = serde_json::from_value(serde_json::json!({
        "text": "children S[0:?]",
        "placement": "source",
        "side": "above",
        "offset": 4.0,
        "width": 90.0,
        "height": 16.0,
        "role": "attribute"
    }))
    .unwrap();
    assert_eq!(label.placement, Some(LabelPlacement::Source));
    assert_eq!(label.side, Some(LabelSide::Above));
    assert_eq!(label.offset, Some(4.0));
    assert_eq!(label.role.as_deref(), Some("attribute"));
    let fraction: ElkLabel =
        serde_json::from_value(serde_json::json!({"text": "x", "placement": 0.25})).unwrap();
    assert_eq!(fraction.placement, Some(LabelPlacement::Fraction(0.25)));
    let back = serde_json::to_value(&label).unwrap();
    assert_eq!(back["placement"], serde_json::json!("source"));
    assert_eq!(back["side"], serde_json::json!("above"));
    assert_eq!(back["offset"], serde_json::json!(4.0));
    assert_eq!(back["role"], serde_json::json!("attribute"));
    let back = serde_json::to_value(&fraction).unwrap();
    assert_eq!(back["placement"], serde_json::json!(0.25));
}

fn x_of(g: &ElkGraph, id: &str) -> f64 {
    g.children.iter().find(|n| n.id == id).unwrap().x.unwrap()
}

fn y_of(g: &ElkGraph, id: &str) -> f64 {
    g.children.iter().find(|n| n.id == id).unwrap().y.unwrap()
}

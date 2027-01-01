//! EXPRESS-G layout requirements (DIM 0.2): self-loop routes, parallel
//! edge separation, shape-aware anchors, label placement, branch
//! fixtures and the DIM adapter's 0.2 support.

use elkr::dim::layout_document;
use elkr::elk::{ElkEdge, ElkGraph, ElkNode};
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

fn shaped(id: &str, w: f64, h: f64, shape: &str) -> ElkNode {
    let mut n = node(id, w, h);
    n.shape = Some(shape.to_string());
    n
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

fn x_of(g: &ElkGraph, id: &str) -> f64 {
    g.children.iter().find(|n| n.id == id).unwrap().x.unwrap()
}

fn y_of(g: &ElkGraph, id: &str) -> f64 {
    g.children.iter().find(|n| n.id == id).unwrap().y.unwrap()
}

fn on_ellipse(px: f64, py: f64, n: &ElkNode) -> bool {
    let (x, y) = (n.x.unwrap(), n.y.unwrap());
    let (w, h) = (n.width.unwrap(), n.height.unwrap());
    let dx = (px - (x + w / 2.0)) / (w / 2.0);
    let dy = (py - (y + h / 2.0)) / (h / 2.0);
    (dx * dx + dy * dy - 1.0).abs() < 1e-9
}

fn fixture(name: &str) -> String {
    let mut path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures");
    path.push(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// ---- self-loops ----

#[test]
fn self_loop_routes_a_loop_section_in_layered() {
    let a = node("a", 100.0, 40.0);
    let mut g = layered(vec![a], vec![edge("loop", "a", "a")]);
    layout::run("layered", &mut g).unwrap();
    let section = &g.edges[0].sections[0];
    let (ax, ay) = (x_of(&g, "a"), y_of(&g, "a"));
    // the loop leaves and re-enters the right side of the node
    assert_eq!(
        section.start_point,
        elkr::Point {
            x: ax + 100.0,
            y: ay + 10.0
        }
    );
    assert_eq!(
        section.end_point,
        elkr::Point {
            x: ax + 100.0,
            y: ay + 30.0
        }
    );
    // and reaches out past the node on two bends
    assert_eq!(section.bend_points.len(), 2);
    assert_eq!(section.bend_points[0].x, ax + 100.0 + 24.0);
    assert_eq!(section.bend_points[0].y, ay + 10.0);
    assert_eq!(section.bend_points[1].x, ax + 100.0 + 24.0);
    assert_eq!(section.bend_points[1].y, ay + 30.0);
    assert_eq!(section.incoming_shape.as_deref(), Some("a"));
    assert_eq!(section.outgoing_shape.as_deref(), Some("a"));
}

#[test]
fn two_self_loops_on_one_node_take_distinct_reaches() {
    let a = node("a", 100.0, 40.0);
    let mut g = layered(
        vec![a],
        vec![edge("children", "a", "a"), edge("parents", "a", "a")],
    );
    layout::run("layered", &mut g).unwrap();
    let first = &g.edges[0].sections[0];
    let second = &g.edges[1].sections[0];
    assert_eq!(first.bend_points[0].x, x_of(&g, "a") + 100.0 + 24.0);
    assert_eq!(second.bend_points[0].x, x_of(&g, "a") + 100.0 + 24.0 + 12.0);
}

#[test]
fn self_loop_on_an_ellipse_attaches_on_the_outline() {
    let mut e = shaped("e", 120.0, 40.0, "ellipse");
    e.x = Some(0.0);
    e.y = Some(0.0);
    let mut g = layered(vec![e], vec![edge("loop", "e", "e")]);
    layout::run("layered", &mut g).unwrap();
    let section = &g.edges[0].sections[0];
    let n = &g.children[0];
    assert!(on_ellipse(section.start_point.x, section.start_point.y, n));
    assert!(on_ellipse(section.end_point.x, section.end_point.y, n));
    assert_eq!(section.bend_points[0].x, n.x.unwrap() + 120.0 + 24.0);
}

// ---- parallel edges ----

#[test]
fn parallel_edges_get_distinct_routes() {
    let a = node("a", 60.0, 40.0);
    let b = node("b", 60.0, 40.0);
    let mut g = layered(
        vec![a, b],
        vec![
            edge("e1", "a", "b"),
            edge("e2", "a", "b"),
            edge("e3", "a", "b"),
        ],
    );
    layout::run("layered", &mut g).unwrap();
    let starts: Vec<f64> = g
        .edges
        .iter()
        .map(|e| e.sections[0].start_point.y)
        .collect();
    let ends: Vec<f64> = g.edges.iter().map(|e| e.sections[0].end_point.y).collect();
    // centred on the unshifted anchor (a's vertical centre) 8 apart
    let center = y_of(&g, "a") + 20.0;
    assert_eq!(starts, vec![center - 8.0, center, center + 8.0]);
    let end_center = y_of(&g, "b") + 20.0;
    assert_eq!(ends, vec![end_center - 8.0, end_center, end_center + 8.0]);
}

#[test]
fn parallel_edges_keep_their_separation_through_orthogonal_bends() {
    let a = node("a", 40.0, 40.0);
    let b = node("b", 40.0, 60.0);
    let mut e1 = edge("e1", "a", "b");
    let mut e2 = edge("e2", "a", "b");
    for e in [&mut e1, &mut e2] {
        e.layout_options.insert("edge.routing", "orthogonal");
    }
    let mut g = layered(vec![a, b], vec![e1, e2]);
    layout::run("layered", &mut g).unwrap();
    let one = &g.edges[0].sections[0];
    let two = &g.edges[1].sections[0];
    assert_eq!(one.start_point.y, two.start_point.y - 8.0);
    assert_eq!(one.end_point.y, two.end_point.y - 8.0);
    assert_eq!(one.bend_points.len(), 2);
    assert_eq!(two.bend_points.len(), 2);
    // the bends follow the shifted anchors
    assert_eq!(one.bend_points[0].y, one.start_point.y);
    assert_eq!(two.bend_points[1].y, two.end_point.y);
    assert_eq!(one.bend_points[0].x, one.bend_points[1].x);
    assert_eq!(two.bend_points[0].x, two.bend_points[1].x);
}

#[test]
fn parallel_edges_on_an_ellipse_stay_on_the_outline() {
    let a = shaped("a", 80.0, 60.0, "ellipse");
    let b = shaped("b", 80.0, 60.0, "ellipse");
    let mut g = layered(
        vec![a, b],
        vec![
            edge("e1", "a", "b"),
            edge("e2", "a", "b"),
            edge("e3", "a", "b"),
        ],
    );
    layout::run("layered", &mut g).unwrap();
    for edge in &g.edges {
        let s = &edge.sections[0];
        assert!(on_ellipse(s.start_point.x, s.start_point.y, &g.children[0]));
        assert!(on_ellipse(s.end_point.x, s.end_point.y, &g.children[1]));
    }
    // the outer edges sit strictly inside the bounding-box side
    let a_right = x_of(&g, "a") + 80.0;
    assert!(g.edges[0].sections[0].start_point.x < a_right);
    assert!(g.edges[2].sections[0].start_point.x < a_right);
    // the middle edge keeps the side midpoint, which is on the ellipse too
    assert_eq!(g.edges[1].sections[0].start_point.x, a_right);
}

#[test]
fn rounded_nodes_project_corner_anchors_onto_the_arc() {
    // a short node: the parallel offsets land inside the 8-unit corner
    // squares, so the anchors pull in from the bounding box
    let a = shaped("a", 80.0, 12.0, "rounded");
    let b = node("b", 80.0, 16.0);
    let mut g = layered(vec![a, b], vec![edge("e1", "a", "b"), edge("e2", "a", "b")]);
    layout::run("layered", &mut g).unwrap();
    let a_right = x_of(&g, "a") + 80.0;
    let first = &g.edges[0].sections[0];
    // the top-shifted anchor is in the top-right corner: pulled inward
    assert!(first.start_point.x < a_right, "{:?}", first.start_point);
    // and lies on the corner arc: radius 6 = min(8, h/2), centred
    // (a_right - 6, a.y + 6)
    let (ax, ay) = (x_of(&g, "a"), y_of(&g, "a"));
    let dx = first.start_point.x - (ax + 80.0 - 6.0);
    let dy = first.start_point.y - (ay + 6.0);
    assert!((dx * dx + dy * dy - 36.0).abs() < 1e-9, "{dx} {dy}");
}

// ---- fixtures: self-loop and branch ----

#[test]
fn person_fixture_routes_its_self_loop_and_branch_labels() {
    let out = layout_document(&fixture("expressg-person.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["dim"], "0.2");
    assert_eq!(
        doc["title"],
        "Complete entity level diagram of example (Page 1 of 1)"
    );
    let children = doc["graph"]["children"].as_array().unwrap();
    let person = children
        .iter()
        .find(|n| n["id"] == "entity-person")
        .unwrap();
    let (px, py) = (person["x"].as_f64().unwrap(), person["y"].as_f64().unwrap());
    assert_eq!(person["shape"], "rect");
    assert_eq!(person["link"]["href"], "1");
    assert_eq!(person["content"][0]["text"], "person");

    let edges = doc["graph"]["edges"].as_array().unwrap();
    let self_loop = edges.iter().find(|e| e["id"] == "self-children").unwrap();
    let sections = self_loop["sections"].as_array().expect("loop routed");
    assert_eq!(sections.len(), 1);
    let start = &sections[0]["startPoint"];
    let end = &sections[0]["endPoint"];
    assert_eq!(start["x"].as_f64().unwrap(), px + 140.0);
    assert_eq!(start["y"].as_f64().unwrap(), py + 10.0);
    assert_eq!(end["x"].as_f64().unwrap(), px + 140.0);
    assert_eq!(end["y"].as_f64().unwrap(), py + 30.0);
    assert_eq!(sections[0]["bendPoints"].as_array().unwrap().len(), 2);
    // both labels (the explicit attribute and its inverse) placed at the source end
    let labels = self_loop["labels"].as_array().unwrap();
    assert_eq!(labels.len(), 2);
    for label in labels {
        assert!(label["x"].is_number(), "label x missing: {label:?}");
        assert!(label["y"].is_number(), "label y missing: {label:?}");
        // placed to the right of the loop, past the node boundary
        assert!(label["x"].as_f64().unwrap() > px + 140.0, "{label:?}");
    }
    // the labels stack outward without overlapping
    let box_of = |label: &serde_json::Value, width: f64| {
        let (cx, top) = (label["x"].as_f64().unwrap(), label["y"].as_f64().unwrap());
        (cx - width / 2.0, top, cx + width / 2.0, top + 18.0)
    };
    let first = box_of(&labels[0], 110.0);
    let second = box_of(&labels[1], 126.0);
    assert!(
        first.2 <= second.0 || second.2 <= first.0,
        "labels overlap: {first:?} vs {second:?}"
    );

    // ONEOF branch labels `1` sit at the source end beside each branch
    for branch in ["subtype-male", "subtype-female"] {
        let edge = edges.iter().find(|e| e["id"] == branch).unwrap();
        let label = &edge["labels"][0];
        assert_eq!(label["text"], "1");
        let lx = label["x"].as_f64().unwrap();
        let ly = label["y"].as_f64().unwrap();
        // just past the person box, beside the branch's source end
        let center_y = ly + 9.0;
        assert!(center_y > py + 40.0, "{branch}: {label:?}");
        assert!(
            center_y < py + 100.0,
            "{branch} drifted to the target: {label:?}"
        );
        assert!(lx > px + 70.0, "{branch}: {label:?}");
    }
}

#[test]
fn total_over_fixture_routes_shape_anchors_on_the_ellipse() {
    let out = layout_document(&fixture("expressg-total-over.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
    let children: Vec<&serde_json::Value> = doc["graph"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .collect();
    let ellipse = children.iter().find(|n| n["id"] == "sc-gender").unwrap();
    assert_eq!(ellipse["shape"], "ellipse");
    let edges = doc["graph"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 3);
    for edge in edges {
        let sections = edge["sections"].as_array().expect("edge routed");
        assert_eq!(sections.len(), 1);
        let start = &sections[0]["startPoint"];
        assert!(start["x"].is_number());
        // the dashed/solid line vocabulary rides along untouched
        assert!(edge["ends"]["target"] == "open-arrow");
        assert!(edge["line"].is_string());
    }
}

#[test]
fn fixtures_match_their_pinned_layout_goldens() {
    for name in ["expressg-person", "expressg-total-over"] {
        let input = fixture(&format!("{name}.json"));
        let out = layout_document(&input).unwrap();
        assert_eq!(
            layout_document(&input).unwrap(),
            out,
            "{name} is not deterministic"
        );
        let mut path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("tests/golden");
        path.push(format!("{name}.laid.json"));
        let golden =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(out, golden, "{name} drifted from its pinned golden");
    }
}

// ---- DIM adapter: nested geometry and 0.2 acceptance ----

#[test]
fn nested_child_geometry_is_merged_recursively() {
    let doc = serde_json::json!({
        "dim": "0.2",
        "notation": "express-g",
        "graph": {
            "id": "root",
            "layoutOptions": { "elk.algorithm": "layered" },
            "children": [
                {
                    "id": "p",
                    "width": 200,
                    "height": 200,
                    "children": [
                        { "id": "q", "width": 60, "height": 40,
                          "children": [{ "id": "r", "width": 20, "height": 10 }] }
                    ]
                }
            ]
        }
    })
    .to_string();
    let out = layout_document(&doc).unwrap();
    let laid: serde_json::Value = serde_json::from_str(&out).unwrap();
    let p = &laid["graph"]["children"][0];
    assert!(p["x"].is_number());
    let q = &p["children"][0];
    assert!(q["x"].is_number(), "child geometry missing: {q}");
    assert!(q["y"].is_number());
    assert!(q["width"].is_number());
    let r = &q["children"][0];
    assert!(r["x"].is_number(), "grandchild geometry missing: {r}");
    assert!(r["y"].is_number());
}

#[test]
fn dim_0_2_documents_lay_out() {
    let doc = serde_json::json!({
        "dim": "0.2",
        "notation": "express-g",
        "graph": {
            "id": "root",
            "children": [
                { "id": "a", "shape": "rect", "width": 100, "height": 40 },
                { "id": "b", "shape": "ellipse", "width": 100, "height": 40 }
            ],
            "edges": [
                { "id": "ab", "sources": ["a"], "targets": ["b"],
                  "line": "dashed", "ends": { "target": "open-circle" } },
                { "id": "aa", "sources": ["a"], "targets": ["a"],
                  "line": "thick", "ends": { "target": "open-circle" } }
            ]
        }
    })
    .to_string();
    let out = layout_document(&doc).unwrap();
    let laid: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(laid["dim"], "0.2");
    let edges = laid["graph"]["edges"].as_array().unwrap();
    assert_eq!(edges[0]["sections"].as_array().unwrap().len(), 1);
    assert_eq!(edges[1]["sections"].as_array().unwrap().len(), 1);
}

//! The layout algorithm surface: one trait, a registry by name.

pub mod box_layout;
pub mod disco;
pub mod fixed;
pub mod force;
pub mod hierarchical;
pub mod layered;
pub mod libavoid;
pub mod mrtree;
pub mod ports;
pub mod radial;
pub mod random;
pub mod rectpacking;
pub mod routing;
pub mod spore_compaction;
pub mod spore_overlap;
pub mod stress;
pub mod topdownpacking;
pub mod vertiflex;

use crate::elk::{EdgeSection, ElkGraph, Point};
use std::collections::BTreeMap;

/// elkrb's padding: every algorithm shifts its result so the bounding
/// box starts here.
pub(crate) const PADDING: f64 = 12.0;

/// SplitMix64: the fixed-seed stream that stands in for elkrb's
/// `Kernel#rand`, so scattered layouts are identical on every run.
pub(crate) struct Scatter(pub u64);

impl Scatter {
    pub fn next_unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64) / (1u64 << 53) as f64
    }
}

/// elkrb's `apply_padding`: shift the laid-out nodes so the bounding
/// box starts at (PADDING, PADDING).
pub(crate) fn apply_padding(graph: &mut ElkGraph) {
    if graph.children.is_empty() {
        return;
    }
    let min_x = graph
        .children
        .iter()
        .map(|n| n.x.unwrap_or(0.0))
        .fold(f64::INFINITY, f64::min);
    let min_y = graph
        .children
        .iter()
        .map(|n| n.y.unwrap_or(0.0))
        .fold(f64::INFINITY, f64::min);
    for node in &mut graph.children {
        node.x = Some(node.x.unwrap_or(0.0) - min_x + PADDING);
        node.y = Some(node.y.unwrap_or(0.0) - min_y + PADDING);
    }
}

/// elkrb's default edge routing: straight sections, center to center.
/// Edges whose endpoints are not on the flat surface skip, as elkrb's
/// EdgeRouter does; self loops route as a loop section off the node's
/// right side, and parallel edges between the same pair shift apart
/// perpendicular to the route.
pub(crate) fn straight_sections(graph: &mut ElkGraph) -> Result<(), LayoutError> {
    let index_of: BTreeMap<String, usize> = graph
        .children
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    let port_of: std::collections::BTreeMap<String, usize> = graph
        .children
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.ports.iter().map(move |p| (p.id.clone(), i)))
        .collect();
    let resolve = |endpoint: &str| -> Option<usize> {
        index_of
            .get(endpoint)
            .copied()
            .or_else(|| port_of.get(endpoint).copied())
    };
    let pairs: Vec<Option<(usize, usize)>> = graph
        .edges
        .iter()
        .map(|e| {
            let src = e.sources.first()?;
            let tgt = e.targets.first()?;
            Some((resolve(src)?, resolve(tgt)?))
        })
        .collect();
    let offsets = routing::parallel_offsets(&pairs);
    let mut loop_counts: BTreeMap<usize, usize> = BTreeMap::new();
    let children = &graph.children;
    for (ei, e) in graph.edges.iter_mut().enumerate() {
        let Some((si, ti)) = pairs[ei] else {
            continue;
        };
        let src = e.sources.first().cloned().unwrap_or_default();
        let tgt = e.targets.first().cloned().unwrap_or_default();
        let sn = &children[si];
        let tn = &children[ti];
        if si == ti {
            let index = {
                let count = loop_counts.entry(si).or_insert(0);
                let index = *count;
                *count += 1;
                index
            };
            let section = routing::self_loop_section(
                &e.id,
                &sn.id,
                sn.shape.as_deref(),
                sn.x.unwrap_or(0.0),
                sn.y.unwrap_or(0.0),
                sn.width.unwrap_or(crate::elk::DEFAULT_NODE_WIDTH),
                sn.height.unwrap_or(crate::elk::DEFAULT_NODE_HEIGHT),
                index,
            );
            e.sections.push(section);
            routing::place_labels(e);
            continue;
        }
        let center = |n: &crate::elk::ElkNode| Point {
            x: n.x.unwrap_or(0.0) + n.width.unwrap_or(crate::elk::DEFAULT_NODE_WIDTH) / 2.0,
            y: n.y.unwrap_or(0.0) + n.height.unwrap_or(crate::elk::DEFAULT_NODE_HEIGHT) / 2.0,
        };
        // an endpoint naming one of the node's ports anchors there
        let mut start = ports::port_anchor(sn, &src)
            .map(|(x, y)| Point { x, y })
            .unwrap_or_else(|| center(sn));
        let mut end = ports::port_anchor(tn, &tgt)
            .map(|(x, y)| Point { x, y })
            .unwrap_or_else(|| center(tn));
        // parallel edges between the same pair shift apart perpendicular
        // to the route; explicit ports pin their endpoints
        let pinned =
            ports::port_anchor(sn, &src).is_some() || ports::port_anchor(tn, &tgt).is_some();
        if offsets[ei] != 0.0 && !pinned {
            let horizontal = (end.x - start.x).abs() >= (end.y - start.y).abs();
            let extent = if horizontal {
                sn.height
                    .unwrap_or(crate::elk::DEFAULT_NODE_HEIGHT)
                    .min(tn.height.unwrap_or(crate::elk::DEFAULT_NODE_HEIGHT))
            } else {
                sn.width
                    .unwrap_or(crate::elk::DEFAULT_NODE_WIDTH)
                    .min(tn.width.unwrap_or(crate::elk::DEFAULT_NODE_WIDTH))
            };
            let limit = (extent / 2.0 - 1.0).max(0.0);
            let delta = offsets[ei].clamp(-limit, limit);
            if horizontal {
                start.y += delta;
                end.y += delta;
            } else {
                start.x += delta;
                end.x += delta;
            }
        }
        let bends = if routing::orthogonal(e) {
            routing::orthogonal_bends(start, end)
        } else {
            Vec::new()
        };
        e.sections.push(EdgeSection {
            id: format!("{}_section", e.id),
            start_point: start,
            end_point: end,
            bend_points: bends,
            incoming_shape: Some(sn.id.clone()),
            outgoing_shape: Some(tn.id.clone()),
        });
        routing::place_labels(e);
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum LayoutError {
    #[error("edge {edge} references unknown node {node}")]
    UnknownNode { edge: String, node: String },
    #[error("unknown layout algorithm {0}; available: {1}")]
    UnknownAlgorithm(String, String),
    #[error("layout of {0} failed: {1}")]
    Failed(String, String),
}

pub trait LayoutAlgorithm: Send + Sync {
    fn name(&self) -> &'static str;
    fn layout(&self, graph: &mut ElkGraph) -> Result<(), LayoutError>;
}

/// The algorithm registry, keyed by the ELK option value of
/// `elk.algorithm`. The list is part of the crate's compatibility
/// surface.
pub fn registry() -> std::collections::BTreeMap<&'static str, Box<dyn LayoutAlgorithm>> {
    let mut m: std::collections::BTreeMap<&'static str, Box<dyn LayoutAlgorithm>> =
        std::collections::BTreeMap::new();
    m.insert("box", Box::new(box_layout::BoxLayout));
    m.insert("disco", Box::new(disco::Disco));
    m.insert("fixed", Box::new(fixed::Fixed));
    m.insert("force", Box::new(force::Force));
    m.insert("layered", Box::new(layered::Layered));
    m.insert("libavoid", Box::new(libavoid::Libavoid));
    m.insert("mrtree", Box::new(mrtree::MRTree));
    m.insert("radial", Box::new(radial::Radial));
    m.insert("random", Box::new(random::Random));
    m.insert("rectpacking", Box::new(rectpacking::RectPacking));
    m.insert(
        "spore-compaction",
        Box::new(spore_compaction::SporeCompaction),
    );
    m.insert("spore-overlap", Box::new(spore_overlap::SporeOverlap));
    m.insert("stress", Box::new(stress::Stress));
    m.insert("topdownpacking", Box::new(topdownpacking::TopdownPacking));
    m.insert("vertiflex", Box::new(vertiflex::VertiFlex));
    m
}

pub fn by_name(name: &str) -> Result<Box<dyn LayoutAlgorithm>, LayoutError> {
    match name {
        "box" => Ok(Box::new(box_layout::BoxLayout)),
        "disco" => Ok(Box::new(disco::Disco)),
        "fixed" => Ok(Box::new(fixed::Fixed)),
        "force" => Ok(Box::new(force::Force)),
        "layered" => Ok(Box::new(layered::Layered)),
        "libavoid" => Ok(Box::new(libavoid::Libavoid)),
        "mrtree" => Ok(Box::new(mrtree::MRTree)),
        "radial" => Ok(Box::new(radial::Radial)),
        "random" => Ok(Box::new(random::Random)),
        "rectpacking" => Ok(Box::new(rectpacking::RectPacking)),
        "spore-compaction" => Ok(Box::new(spore_compaction::SporeCompaction)),
        "spore-overlap" => Ok(Box::new(spore_overlap::SporeOverlap)),
        "stress" => Ok(Box::new(stress::Stress)),
        "topdownpacking" => Ok(Box::new(topdownpacking::TopdownPacking)),
        "vertiflex" => Ok(Box::new(vertiflex::VertiFlex)),
        other => {
            let r = registry();
            Err(LayoutError::UnknownAlgorithm(
                other.to_string(),
                r.keys()
                    .map(|k| k.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            ))
        }
    }
}

/// Apply the algorithm named in the graph's `elk.algorithm` option
/// (default: `layered`, the ELK default too), after the port
/// constraint pre-pass.
pub fn apply(graph: &mut ElkGraph) -> Result<(), LayoutError> {
    let name = graph
        .layout_options
        .get("elk.algorithm")
        .cloned()
        .unwrap_or_else(|| "layered".to_string());
    run(&name, graph)
}

/// Run the named algorithm after the port constraint pre-pass —
/// elkrb's pipeline order, exposed so callers bypassing `apply` keep
/// the same behavior.
pub fn run(name: &str, graph: &mut ElkGraph) -> Result<(), LayoutError> {
    ports::apply_port_constraints(graph);
    by_name(name)?.layout(graph)
}

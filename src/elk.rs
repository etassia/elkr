//! ELK JSON compatibility model.
//!
//! The interchange format is the ELK JSON graph that elkjs and elkrb speak:
//! nodes carry geometry, edges reference endpoint ids, and layout options
//! ride on the root as a string-to-string map. Positions are absent on
//! input and present on output; elkr fills them in.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_NODE_SPACING: f64 = 20.0;
pub const DEFAULT_LAYER_SPACING: f64 = 60.0;
pub const DEFAULT_NODE_WIDTH: f64 = 40.0;
pub const DEFAULT_NODE_HEIGHT: f64 = 40.0;

/// A layout-option map: ELK option keys to string values.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(transparent)]
pub struct LayoutOptions(pub BTreeMap<String, String>);

impl LayoutOptions {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn insert(&mut self, key: &str, value: &str) {
        self.0.insert(key.to_string(), value.to_string());
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        self.0.get(key)
    }

    pub fn get_parsed<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.0.get(key).and_then(|v| v.parse().ok())
    }

    pub fn direction(&self) -> Direction {
        match self.0.get("elk.direction").map(String::as_str) {
            Some("DOWN") => Direction::Down,
            Some("UP") => Direction::Up,
            Some("LEFT") => Direction::Left,
            _ => Direction::Right,
        }
    }

    /// The gap between nodes inside one layer (ELK: elk.spacing.nodeNode;
    /// elkrb carries the same knob).
    pub fn node_spacing(&self) -> f64 {
        self.get_parsed("elk.spacing.nodeNode")
            .unwrap_or(DEFAULT_NODE_SPACING)
    }

    /// The gap between layers (ELK:
    /// elk.layered.spacing.nodeNodeBetweenLayers, falling back to
    /// elk.spacing.nodeNode).
    pub fn layer_spacing(&self) -> f64 {
        self.get_parsed("elk.layered.spacing.nodeNodeBetweenLayers")
            .or_else(|| self.get_parsed("elk.spacing.nodeNode"))
            .unwrap_or(DEFAULT_LAYER_SPACING)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Right,
    Left,
    Down,
    Up,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElkGraph {
    pub id: String,
    #[serde(default)]
    pub children: Vec<ElkNode>,
    #[serde(default)]
    pub edges: Vec<ElkEdge>,
    #[serde(default, skip_serializing_if = "LayoutOptions::is_empty")]
    pub layout_options: LayoutOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElkNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ElkNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<ElkLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<ElkPort>,
    /// The drawn outline of the node (DIM 0.2 `shape`): `rect` (the
    /// default when absent), `rounded` or `ellipse`. The shape only
    /// affects where edges anchor on the node boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
}

/// The shape names elkr understands. Anything else is treated as `rect`.
pub const SHAPE_RECT: &str = "rect";
pub const SHAPE_ROUNDED: &str = "rounded";
pub const SHAPE_ELLIPSE: &str = "ellipse";

/// A fixed connection point on a node's boundary. The side may stay
/// undefined; the constraint pass detects it from the position.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElkPort {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default = "default_port_side")]
    pub side: String,
    #[serde(default = "default_port_index")]
    pub index: i64,
}

fn default_port_side() -> String {
    "UNDEFINED".to_string()
}

fn default_port_index() -> i64 {
    -1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElkLabel {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// Where along the edge route the label sits (DIM 0.2
    /// `labels[].placement`). Absent keeps elkrb's CENTER placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<LabelPlacement>,
    /// Which side of the route the label sits on (DIM 0.2 `labels[].side`).
    /// Absent means `above`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<LabelSide>,
    /// Gap between the label box and the route (or its endpoint node);
    /// default 5.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
    /// Free-form role carried through untouched (DIM 0.2 `labels[].role`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// A label placement along the edge route: the named ends/middle, or a
/// fraction of the route length from the source (0.0..=1.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelPlacement {
    Source,
    Middle,
    Target,
    Fraction(f64),
}

impl LabelPlacement {
    /// The arc-length fraction this placement names, if fixed. `Source`
    /// and `Target` are resolved by the label pass to a clearance
    /// distance from the endpoint rather than a bare fraction.
    pub fn fraction(self) -> Option<f64> {
        match self {
            LabelPlacement::Middle => Some(0.5),
            LabelPlacement::Fraction(t) => Some(t.clamp(0.0, 1.0)),
            LabelPlacement::Source | LabelPlacement::Target => None,
        }
    }
}

impl std::fmt::Display for LabelPlacement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LabelPlacement::Source => f.write_str("source"),
            LabelPlacement::Middle => f.write_str("middle"),
            LabelPlacement::Target => f.write_str("target"),
            LabelPlacement::Fraction(t) => write!(f, "{t}"),
        }
    }
}

impl Serialize for LabelPlacement {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            LabelPlacement::Source => serializer.serialize_str("source"),
            LabelPlacement::Middle => serializer.serialize_str("middle"),
            LabelPlacement::Target => serializer.serialize_str("target"),
            LabelPlacement::Fraction(t) => serializer.serialize_f64(*t),
        }
    }
}

impl<'de> Deserialize<'de> for LabelPlacement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PlacementVisitor;
        impl<'de> serde::de::Visitor<'de> for PlacementVisitor {
            type Value = LabelPlacement;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("\"source\", \"middle\", \"target\" or a number between 0 and 1")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "source" => Ok(LabelPlacement::Source),
                    "middle" => Ok(LabelPlacement::Middle),
                    "target" => Ok(LabelPlacement::Target),
                    other => Err(E::unknown_variant(other, &["source", "middle", "target"])),
                }
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value))
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value as f64))
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(LabelPlacement::Fraction(value as f64))
            }
        }
        deserializer.deserialize_any(PlacementVisitor)
    }
}

/// The screen-space side of the route a label sits on (DIM 0.2
/// `labels[].side`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelSide {
    Above,
    Below,
    Left,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElkEdge {
    pub id: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub targets: Vec<String>,
    /// Layout output: the routed sections of the edge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<EdgeSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<ElkLabel>,
    #[serde(default, skip_serializing_if = "LayoutOptions::is_empty")]
    pub layout_options: LayoutOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeSection {
    pub id: String,
    pub start_point: Point,
    pub end_point: Point,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bend_points: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming_shape: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outgoing_shape: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl ElkGraph {
    /// The flat child list is the layout surface of v0.1; nested
    /// hierarchies are processed per level in a later version.
    pub fn flat_children(&self) -> &[ElkNode] {
        &self.children
    }

    pub fn find_node(&self, id: &str) -> Option<&ElkNode> {
        self.children.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut ElkNode> {
        self.children.iter_mut().find(|n| n.id == id)
    }
}

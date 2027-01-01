//! The DIM adapter: the Diagram Interchange Model rides the same
//! layout as everything else. A DIM document's `graph` is the ELK JSON
//! graph elkr speaks, so the adapter lifts it out, lays it out
//! (honoring the document's `layoutOptions` — DIM's default
//! `elk.algorithm` is layered, like ELK's), and merges the positions
//! and edge sections back into the document, leaving every field the
//! engine does not speak — `content` blocks, `style`, `notation`,
//! and the DIM 0.2 drawing vocabulary — exactly as it arrived.

use crate::elk::{ElkGraph, LabelPlacement, LabelSide};
use serde_json::Value;

pub const SUPPORTED_VERSION: &str = "0.2";
/// The DIM document versions this adapter lays out: 0.1 and 0.2.
pub const SUPPORTED_VERSIONS: &[&str] = &["0.1", "0.2"];

#[derive(Debug, thiserror::Error)]
pub enum DimError {
    #[error("DIM version {0} is not supported; this adapter speaks 0.1 and 0.2")]
    Unsupported(String),
    #[error("invalid DIM document: {0}")]
    Invalid(String),
    #[error(transparent)]
    Layout(#[from] super::LayoutError),
    #[error("json: {0}")]
    Json(String),
}

/// Lays out a DIM 0.1 or 0.2 document and returns the document JSON
/// with the positions, edge sections and label positions merged in.
pub fn layout_document(json: &str) -> Result<String, DimError> {
    let mut document: Value =
        serde_json::from_str(json).map_err(|e| DimError::Json(e.to_string()))?;
    let version = document
        .get("dim")
        .and_then(Value::as_str)
        .unwrap_or("missing")
        .to_string();
    if !SUPPORTED_VERSIONS.contains(&version.as_str()) {
        return Err(DimError::Unsupported(version));
    }
    let mut graph_value = document
        .get_mut("graph")
        .ok_or_else(|| DimError::Invalid("the document carries no graph".to_string()))?
        .take();
    let mut graph: ElkGraph = serde_json::from_value(graph_value.clone())
        .map_err(|e| DimError::Invalid(e.to_string()))?;
    if version == "0.2" {
        // DIM 0.2 `labels[]` entries default to placement middle, side
        // above and offset 0; a label carrying none of the three would
        // otherwise read as the 0.1 CENTER placement.
        for edge in &mut graph.edges {
            for label in &mut edge.labels {
                if label.placement.is_none() && label.side.is_none() && label.offset.is_none() {
                    label.placement = Some(LabelPlacement::Middle);
                    label.side = Some(LabelSide::Above);
                    label.offset = Some(0.0);
                }
            }
        }
    }
    crate::apply(&mut graph)?;
    let laid = serde_json::to_value(&graph).map_err(|e| DimError::Json(e.to_string()))?;
    merge_geometry(&mut graph_value, &laid);
    *document.get_mut("graph").expect("checked above") = graph_value;
    serde_json::to_string(&document).map_err(|e| DimError::Json(e.to_string()))
}

/// Copy the layout output — node geometry (recursively through nested
/// children), edge sections and label positions — into the original
/// graph value; everything else the document carried stays.
fn merge_geometry(original: &mut Value, laid: &Value) {
    if let (Some(children), Some(laid_children)) = (
        original.get_mut("children").and_then(Value::as_array_mut),
        laid.get("children").and_then(Value::as_array),
    ) {
        merge_children(children, laid_children);
    }
    if let (Some(edges), Some(laid_edges)) = (
        original.get_mut("edges").and_then(Value::as_array_mut),
        laid.get("edges").and_then(Value::as_array),
    ) {
        for edge in edges {
            let Some(id) = edge.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(laid_edge) = laid_edges
                .iter()
                .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
            else {
                continue;
            };
            if let Some(sections) = laid_edge.get("sections") {
                edge["sections"] = sections.clone();
            }
            if let (Some(labels), Some(laid_labels)) = (
                edge.get_mut("labels").and_then(Value::as_array_mut),
                laid_edge.get("labels").and_then(Value::as_array),
            ) {
                for (label, laid_label) in labels.iter_mut().zip(laid_labels) {
                    for field in ["x", "y"] {
                        if let Some(value) = laid_label.get(field) {
                            label[field] = value.clone();
                        }
                    }
                }
            }
        }
    }
}

/// Merge one level of node geometry, recursing into nested children.
fn merge_children(original: &mut [Value], laid: &[Value]) {
    for child in original {
        let Some(id) = child.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(laid_child) = laid
            .iter()
            .find(|c| c.get("id").and_then(Value::as_str) == Some(id))
        else {
            continue;
        };
        for field in ["x", "y", "width", "height"] {
            if let Some(value) = laid_child.get(field) {
                child[field] = value.clone();
            }
        }
        if let (Some(grandchildren), Some(laid_grandchildren)) = (
            child.get_mut("children").and_then(Value::as_array_mut),
            laid_child.get("children").and_then(Value::as_array),
        ) {
            merge_children(grandchildren, laid_grandchildren);
        }
    }
}

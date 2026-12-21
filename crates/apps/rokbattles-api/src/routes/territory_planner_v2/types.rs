//! Wire schema for immutable, shared territory plans.

use serde::{Deserialize, Serialize};

/// The planner behavior stored in a shared plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TerritoryMode {
    Territory,
    Baulur,
}

/// The editable plan stored for a share, excluding derived rendering data.
///
/// Unknown fields are rejected. Camera state, rendered paths, and arbitrary
/// metadata are intentionally absent from this contract.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerritoryPlan {
    pub version: u8,
    pub map: String,
    pub mode: TerritoryMode,
    pub alliances: Vec<PlanAlliance>,
    pub annotations: Vec<PlanAnnotation>,
    pub buildings: Vec<PlanBuilding>,
    pub routes: Vec<PlanRoute>,
}

/// A named alliance referenced by buildings and assigned passes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlanAlliance {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// A supported annotation primitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AnnotationKind {
    Line,
    Arrow,
    Circle,
    Text,
    Marker,
}

/// A bounded annotation in native map coordinates.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlanAnnotation {
    pub id: String,
    pub kind: AnnotationKind,
    pub points: Vec<[f64; 2]>,
    pub color: String,
    pub width: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A planned building associated with one alliance.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanBuilding {
    pub id: String,
    pub kind: String,
    pub alliance_id: String,
    pub x: f64,
    pub y: f64,
}

/// A Baulur route through catalog sites and assigned passes.
///
/// New documents require one `commander` string, which is empty when unassigned.
/// Deserialization also accepts the former two-element `commanders` field so
/// existing immutable snapshots remain readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRoute {
    pub id: String,
    pub name: String,
    pub color: String,
    pub commander: String,
    pub site_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_site_id: Option<String>,
    pub passes: Vec<PlanPass>,
}

#[derive(Default)]
struct Present<T>(Option<T>);

// Presence is tracked separately from the value so null and absent fields cannot
// collapse into the same `Option` state during compatibility deserialization.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Present<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

// This wire type keeps legacy input handling out of the current serialized shape.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlanRouteWire {
    id: String,
    name: String,
    color: String,
    #[serde(default)]
    commander: Present<String>,
    #[serde(default)]
    commanders: Present<[String; 2]>,
    site_ids: Vec<String>,
    #[serde(default)]
    start_site_id: Option<String>,
    passes: Vec<PlanPass>,
}

impl<'de> Deserialize<'de> for PlanRoute {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = PlanRouteWire::deserialize(deserializer)?;
        let commander = match (wire.commander.0, wire.commanders.0) {
            (Some(commander), None) => commander,
            (None, Some([primary, secondary])) => {
                if primary.is_empty() {
                    secondary
                } else {
                    primary
                }
            }
            (Some(_), Some(_)) => {
                return Err(serde::de::Error::custom("commander fields are mutually exclusive"));
            }
            (None, None) => return Err(serde::de::Error::missing_field("commander")),
        };
        Ok(Self {
            id: wire.id,
            name: wire.name,
            color: wire.color,
            commander,
            site_ids: wire.site_ids,
            start_site_id: wire.start_site_id,
            passes: wire.passes,
        })
    }
}

/// A pass reference with an alliance assignment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanPass {
    pub site_id: String,
    pub alliance_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_should_reject_unknown_fields() {
        let json = r##"{"version":2,"map":"ark","mode":"territory","alliances":[],"annotations":[],"buildings":[],"routes":[],"metadata":{"url":"http://127.0.0.1"}}"##;
        serde_json::from_str::<TerritoryPlan>(json).expect_err("metadata should be rejected");
    }

    #[test]
    fn route_wire_format_should_normalize_legacy_commander_slots() {
        let legacy = r##"{"id":"r1","name":"Route","color":"#ffffff","commanders":["","Secondary"],"siteIds":[],"passes":[]}"##;
        let route: PlanRoute =
            serde_json::from_str(legacy).expect("legacy route should deserialize");
        assert_eq!(route.commander, "Secondary");
        let serialized = serde_json::to_value(&route).expect("route should serialize");
        assert_eq!(serialized["commander"], "Secondary");
        assert!(serialized.get("commanders").is_none());
    }

    #[test]
    fn route_wire_format_should_reject_ambiguous_or_malformed_commander_fields() {
        for json in [
            r##"{"id":"r1","name":"Route","color":"#ffffff","commander":"One","commanders":["One","Two"],"siteIds":[],"passes":[]}"##,
            r##"{"id":"r1","name":"Route","color":"#ffffff","commander":null,"siteIds":[],"passes":[]}"##,
            r##"{"id":"r1","name":"Route","color":"#ffffff","commanders":["One"],"siteIds":[],"passes":[]}"##,
        ] {
            serde_json::from_str::<PlanRoute>(json).expect_err("invalid commander wire form");
        }
    }
}

//! Bounded validation for new and stored territory plans.

use rustc_hash::FxHashSet;

use crate::{db::TerritoryMapCatalog, error::ApiError};

use super::types::{AnnotationKind, TerritoryMode, TerritoryPlan};

const MAX_ALLIANCES: usize = 64;
const MAX_ANNOTATIONS: usize = 500;
const MAX_BUILDINGS: usize = 10_000;
const MAX_ROUTES: usize = 5;
const MAX_ROUTE_SITES: usize = 512;
const MAX_PASSES: usize = 128;
const MAX_ID_BYTES: usize = 64;
const MAX_NAME_BYTES: usize = 80;
const MAX_TEXT_BYTES: usize = 500;
const MAX_TEXT_ANNOTATIONS: usize = 128;

pub(super) fn validate_plan(
    plan: &TerritoryPlan,
    catalog: &TerritoryMapCatalog,
) -> Result<(), ApiError> {
    validate_plan_with_alliance_names(plan, catalog, validate_alliance_name)
}

// Stored snapshots use the former alliance-name bound on reads. New writes use
// the shorter tag limit, but that later UI constraint must not invalidate old URLs.
pub(super) fn validate_stored_plan(
    plan: &TerritoryPlan,
    catalog: &TerritoryMapCatalog,
) -> Result<(), ApiError> {
    validate_plan_with_alliance_names(plan, catalog, validate_name)
}

// Apply count limits before building lookup tables, then validate every foreign
// key against catalog metadata. This keeps allocation and cross-reference work
// bounded for both requests and persisted documents.
fn validate_plan_with_alliance_names(
    plan: &TerritoryPlan,
    catalog: &TerritoryMapCatalog,
    validate_alliance_name: fn(&str) -> Result<(), ApiError>,
) -> Result<(), ApiError> {
    if plan.version != 2 || plan.map != catalog.map {
        return invalid_plan();
    }
    match plan.mode {
        TerritoryMode::Territory if !plan.routes.is_empty() => return invalid_plan(),
        TerritoryMode::Baulur
            if catalog.ruleset != crate::db::TerritoryRuleset::Home
                || catalog.season != crate::db::TerritorySeason::Preparation
                || !catalog.categories.iter().any(|category| category == "canyons") =>
        {
            return invalid_plan();
        }
        TerritoryMode::Territory | TerritoryMode::Baulur => {}
    }
    bounded_len(&plan.alliances, MAX_ALLIANCES)?;
    bounded_len(&plan.annotations, MAX_ANNOTATIONS)?;
    bounded_len(&plan.buildings, MAX_BUILDINGS)?;
    bounded_len(&plan.routes, MAX_ROUTES)?;
    if plan.alliances.is_empty() {
        return invalid_plan();
    }

    let mut object_ids = FxHashSet::default();
    let mut alliance_ids = FxHashSet::default();
    let mut text_annotations = 0;
    for alliance in &plan.alliances {
        validate_id(&alliance.id)?;
        validate_alliance_name(&alliance.name)?;
        validate_color(&alliance.color)?;
        if !alliance_ids.insert(alliance.id.as_str()) || !object_ids.insert(alliance.id.as_str()) {
            return invalid_plan();
        }
    }

    for annotation in &plan.annotations {
        validate_object_id(&annotation.id, &mut object_ids)?;
        validate_color(&annotation.color)?;
        let valid_cardinality = match annotation.kind {
            AnnotationKind::Line => (2..=256).contains(&annotation.points.len()),
            AnnotationKind::Arrow | AnnotationKind::Circle => annotation.points.len() == 2,
            AnnotationKind::Text | AnnotationKind::Marker => annotation.points.len() == 1,
        };
        if !(1..=3).contains(&annotation.width) || !valid_cardinality {
            return invalid_plan();
        }
        for point in &annotation.points {
            validate_point(*point, catalog.bounds)?;
        }
        match (&annotation.kind, &annotation.text) {
            (AnnotationKind::Text, Some(text))
                if !text.trim().is_empty()
                    && text.len() <= MAX_TEXT_BYTES
                    && !text.chars().any(char::is_control) =>
            {
                text_annotations += 1;
                if text_annotations > MAX_TEXT_ANNOTATIONS {
                    return invalid_plan();
                }
            }
            (AnnotationKind::Text, _) | (_, Some(_)) => return invalid_plan(),
            (_, None) => {}
        }
    }

    let mut building_counts = rustc_hash::FxHashMap::default();
    for building in &plan.buildings {
        validate_object_id(&building.id, &mut object_ids)?;
        if building.kind == "horse" && !catalog.supports_horse {
            return invalid_plan();
        }
        let Some(rule) = catalog.buildings.get(&building.kind) else { return invalid_plan() };
        if !alliance_ids.contains(building.alliance_id.as_str()) {
            return invalid_plan();
        }
        let count = building_counts
            .entry((building.alliance_id.as_str(), building.kind.as_str()))
            .or_insert(0_u32);
        *count += 1;
        if *count > rule.limit {
            return invalid_plan();
        }
        validate_point([building.x, building.y], catalog.bounds)?;
    }

    let sites: rustc_hash::FxHashMap<_, _> =
        catalog.sites.iter().map(|site| (site.id.as_str(), site)).collect();
    let mut assigned_sites = FxHashSet::default();
    let mut assigned_passes = FxHashSet::default();
    for route in &plan.routes {
        validate_object_id(&route.id, &mut object_ids)?;
        validate_name(&route.name)?;
        validate_color(&route.color)?;
        if !route.commander.is_empty() {
            validate_name(&route.commander)?;
        }
        bounded_len(&route.site_ids, MAX_ROUTE_SITES)?;
        bounded_len(&route.passes, MAX_PASSES)?;
        if route.site_ids.iter().any(|id| {
            !id.starts_with("canyons:")
                || !sites.contains_key(id.as_str())
                || !assigned_sites.insert(id.as_str())
        }) {
            return invalid_plan();
        }
        if route.start_site_id.as_ref().is_some_and(|id| !route.site_ids.contains(id)) {
            return invalid_plan();
        }
        for pass in &route.passes {
            let Some(site) = sites.get(pass.site_id.as_str()) else { return invalid_plan() };
            if site.kind != "pass"
                || !alliance_ids.contains(pass.alliance_id.as_str())
                || !assigned_passes.insert(pass.site_id.as_str())
            {
                return invalid_plan();
            }
        }
    }
    Ok(())
}

fn validate_point(point: [f64; 2], bounds: [f64; 4]) -> Result<(), ApiError> {
    if point.into_iter().chain(bounds).any(|value| !value.is_finite())
        || point[0] < bounds[0]
        || point[0] > bounds[2]
        || point[1] < bounds[1]
        || point[1] > bounds[3]
    {
        return invalid_plan();
    }
    Ok(())
}

fn validate_object_id<'a>(id: &'a str, ids: &mut FxHashSet<&'a str>) -> Result<(), ApiError> {
    validate_id(id)?;
    if !ids.insert(id) {
        return invalid_plan();
    }
    Ok(())
}

fn validate_id(value: &str) -> Result<(), ApiError> {
    if value.is_empty() || value.len() > MAX_ID_BYTES || !value.bytes().all(is_identifier_byte) {
        return invalid_plan();
    }
    Ok(())
}

fn validate_name(value: &str) -> Result<(), ApiError> {
    if value.is_empty() || value.len() > MAX_NAME_BYTES || value.chars().any(char::is_control) {
        return invalid_plan();
    }
    Ok(())
}

fn validate_alliance_name(value: &str) -> Result<(), ApiError> {
    if value.trim().is_empty() || value.chars().count() > 4 || value.chars().any(char::is_control) {
        return invalid_plan();
    }
    Ok(())
}

fn validate_color(value: &str) -> Result<(), ApiError> {
    if value.len() != 7
        || !value.starts_with('#')
        || !value.bytes().skip(1).all(|byte| byte.is_ascii_hexdigit())
    {
        return invalid_plan();
    }
    Ok(())
}

pub(super) fn validate_token(value: &str, field: &str) -> Result<(), ApiError> {
    if value.is_empty() || value.len() > 64 || !value.bytes().all(is_identifier_byte) {
        return Err(ApiError::bad_request(format!("invalid {field}")));
    }
    Ok(())
}

fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':')
}

fn bounded_len<T>(values: &[T], maximum: usize) -> Result<(), ApiError> {
    if values.len() > maximum {
        return invalid_plan();
    }
    Ok(())
}

fn invalid_plan<T>() -> Result<T, ApiError> {
    Err(ApiError::bad_request("invalid territory plan"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::{
        MAX_BODY_BYTES,
        types::{PlanAlliance, PlanAnnotation, PlanBuilding, PlanPass, PlanRoute},
    };
    use super::*;
    use crate::db::{TerritoryBuildingRule, TerritoryRuleset, TerritorySeason, TerritorySite};

    fn catalog() -> TerritoryMapCatalog {
        TerritoryMapCatalog {
            schema_version: 2,
            map: "ark".into(),
            name: "Ark".into(),
            season: TerritorySeason::Preparation,
            order: 1,
            bounds: [0.0, 0.0, 100.0, 100.0],
            pixel_size: [1024, 1024],
            categories: vec!["canyons".into()],
            assets: BTreeMap::new(),
            structure_icons: BTreeMap::new(),
            building_icons: BTreeMap::new(),
            site_icons: BTreeMap::new(),
            buildings: BTreeMap::from([("flag".into(), TerritoryBuildingRule { limit: 500 })]),
            structure_rules: BTreeMap::new(),
            resource_production_per_hour: BTreeMap::new(),
            costs: BTreeMap::new(),
            ruleset: TerritoryRuleset::Home,
            native_map_size: 100,
            supports_horse: false,
            sites: vec![TerritorySite {
                id: "canyons:1".into(),
                kind: "camp".into(),
                x: 10.0,
                y: 10.0,
            }],
        }
    }

    fn plan() -> TerritoryPlan {
        TerritoryPlan {
            version: 2,
            map: "ark".into(),
            mode: TerritoryMode::Territory,
            alliances: vec![PlanAlliance {
                id: "a1".into(),
                name: "ROKB".into(),
                color: "#aabbcc".into(),
            }],
            annotations: vec![],
            buildings: vec![],
            routes: vec![],
        }
    }

    #[test]
    fn validation_should_accept_minimal_plan() {
        validate_plan(&plan(), &catalog()).expect("minimal plan should validate");
    }

    #[test]
    fn validation_should_allow_up_to_sixty_four_alliances() {
        let mut value = plan();
        value.alliances = (0..64)
            .map(|index| PlanAlliance {
                id: format!("a{index}"),
                name: format!("A{index}"),
                color: "#aabbcc".into(),
            })
            .collect();

        validate_plan(&value, &catalog()).expect("64 alliances should be shareable");
        validate_stored_plan(&value, &catalog()).expect("64 alliances should remain readable");

        value.alliances.push(PlanAlliance {
            id: "a64".into(),
            name: "A64".into(),
            color: "#aabbcc".into(),
        });
        assert!(validate_plan(&value, &catalog()).is_err());
        assert!(validate_stored_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_accept_sixteen_alliances_with_five_hundred_flags_each() {
        let mut value = plan();

        value.alliances = (0..16)
            .map(|index| PlanAlliance {
                id: format!("a{index}"),
                name: format!("A{index}"),
                color: "#aabbcc".into(),
            })
            .collect();

        value.buildings = value
            .alliances
            .iter()
            .flat_map(|alliance| {
                (0..500).map(|index| PlanBuilding {
                    id: format!("{}-b{index}", alliance.id),
                    kind: "flag".into(),
                    alliance_id: alliance.id.clone(),
                    x: 10.0,
                    y: 10.0,
                })
            })
            .collect();

        validate_plan(&value, &catalog())
            .expect("all alliances' flags should fit in a shared plan");
        assert!(serde_json::to_vec(&value).unwrap().len() <= MAX_BODY_BYTES);
    }

    #[test]
    fn validation_should_reject_buildings_above_the_total_budget() {
        let mut value = plan();
        let mut catalog = catalog();
        catalog.buildings.get_mut("flag").unwrap().limit = 20_000;

        value.buildings = (0..=MAX_BUILDINGS)
            .map(|index| PlanBuilding {
                id: format!("b{index}"),
                kind: "flag".into(),
                alliance_id: "a1".into(),
                x: 10.0,
                y: 10.0,
            })
            .collect();

        assert!(validate_plan(&value, &catalog).is_err());
    }

    #[test]
    fn validation_should_bound_alliance_names_by_unicode_scalar_count() {
        let mut value = plan();
        value.alliances[0].name = "王国🛡A".into();
        validate_plan(&value, &catalog()).expect("four or fewer Unicode scalars should validate");

        value.alliances[0].name = "ABCDE".into();
        assert!(validate_plan(&value, &catalog()).is_err());
        value.alliances[0].name = " \t ".into();
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn stored_plan_validation_should_accept_legacy_alliance_names() {
        let mut value = plan();
        value.alliances[0].name = "Legacy Alliance".into();
        assert!(validate_plan(&value, &catalog()).is_err());
        validate_stored_plan(&value, &catalog())
            .expect("a previously valid immutable snapshot should remain readable");
    }

    #[test]
    fn validation_should_reject_non_finite_or_out_of_bounds_points() {
        let mut value = plan();
        value.annotations.push(PlanAnnotation {
            id: "n1".into(),
            kind: AnnotationKind::Marker,
            points: vec![[101.0, 5.0]],
            color: "#ffffff".into(),
            width: 1,
            text: None,
        });
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_enforce_annotation_cardinality_and_text_controls() {
        let mut value = plan();
        value.annotations.push(PlanAnnotation {
            id: "n1".into(),
            kind: AnnotationKind::Text,
            points: vec![[10.0, 10.0], [20.0, 20.0]],
            color: "#ffffff".into(),
            width: 1,
            text: Some("unsafe\nlabel".into()),
        });
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_reject_sites_assigned_to_multiple_routes() {
        let mut value = plan();
        value.mode = TerritoryMode::Baulur;
        let route = PlanRoute {
            id: "r1".into(),
            name: "Route".into(),
            color: "#ffffff".into(),
            commander: "One".into(),
            site_ids: vec!["canyons:1".into()],
            start_site_id: Some("canyons:1".into()),
            passes: vec![],
        };
        value.routes = vec![route.clone(), PlanRoute { id: "r2".into(), ..route }];
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_allow_an_optional_baulur_commander() {
        let mut value = plan();
        value.mode = TerritoryMode::Baulur;
        value.routes.push(PlanRoute {
            id: "r1".into(),
            name: "Route".into(),
            color: "#ffffff".into(),
            commander: String::new(),
            site_ids: vec!["canyons:1".into()],
            start_site_id: None,
            passes: vec![],
        });
        validate_plan(&value, &catalog()).expect("empty commander slots should be optional");

        value.routes[0].commander = "Primary".into();
        validate_plan(&value, &catalog()).expect("one commander should be accepted");

        value.routes[0].commander = "unsafe\nname".into();
        assert!(validate_plan(&value, &catalog()).is_err());
        value.routes[0].commander = "x".repeat(MAX_NAME_BYTES + 1);
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_bound_route_passes_to_navigation_capacity() {
        let mut value = plan();
        value.mode = TerritoryMode::Baulur;
        value.routes.push(PlanRoute {
            id: "r1".into(),
            name: "Route".into(),
            color: "#ffffff".into(),
            commander: "One".into(),
            site_ids: vec![],
            start_site_id: None,
            passes: (0..=MAX_PASSES)
                .map(|_| PlanPass { site_id: "canyons:1".into(), alliance_id: "a1".into() })
                .collect(),
        });
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_enforce_building_limits_per_alliance() {
        let mut value = plan();
        value.buildings = (0..501)
            .map(|index| PlanBuilding {
                id: format!("b{index}"),
                kind: "flag".into(),
                alliance_id: "a1".into(),
                x: 10.0,
                y: 10.0,
            })
            .collect();
        assert!(validate_plan(&value, &catalog()).is_err());
    }

    #[test]
    fn validation_should_allow_one_horse_only_on_supported_maps() {
        let horse = PlanBuilding {
            id: "horse-1".into(),
            kind: "horse".into(),
            alliance_id: "a1".into(),
            x: 10.0,
            y: 10.0,
        };
        let mut supported = catalog();
        supported.supports_horse = true;
        supported.buildings.insert("horse".into(), TerritoryBuildingRule { limit: 1 });
        let mut value = plan();
        value.buildings.push(horse.clone());
        validate_plan(&value, &supported).expect("supported map should allow one horse");

        let mut unsupported = catalog();
        unsupported.buildings.insert("horse".into(), TerritoryBuildingRule { limit: 1 });
        assert!(validate_plan(&value, &unsupported).is_err());
        value.buildings.push(PlanBuilding { id: "horse-2".into(), ..horse });
        assert!(validate_plan(&value, &supported).is_err());
    }
}

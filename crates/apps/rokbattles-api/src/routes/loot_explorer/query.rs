//! Request parsing and MongoDB filter construction for Loot Explorer.

use mongodb::bson::{Document, doc};
use rustc_hash::FxHashMap;

use crate::error::ApiError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LevelRequest {
    kind: Option<i32>,
    levels: Option<Vec<i32>>,
}

impl LevelRequest {
    pub(super) fn filter(&self) -> Document {
        let mut filter = Document::new();
        if let Some(kind) = self.kind {
            filter.insert("kind", kind);
        }
        if let Some(levels) = &self.levels {
            filter.insert("level", doc! { "$in": levels });
        }

        filter
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KindRequest {
    kind: Option<i32>,
}

impl KindRequest {
    pub(super) fn filter(&self) -> Document {
        self.kind.map(|kind| doc! { "kind": kind }).unwrap_or_default()
    }
}

pub(super) fn parse_level_request(
    params: &FxHashMap<String, String>,
) -> Result<LevelRequest, ApiError> {
    Ok(LevelRequest {
        kind: parse_optional_i32(params, "kind")?,
        levels: parse_optional_i32_list(params, "level")?,
    })
}

pub(super) fn parse_kind_request(
    params: &FxHashMap<String, String>,
) -> Result<KindRequest, ApiError> {
    Ok(KindRequest { kind: parse_optional_i32(params, "kind")? })
}

fn parse_optional_i32(
    params: &FxHashMap<String, String>,
    key: &str,
) -> Result<Option<i32>, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };

    raw.parse::<i32>().map(Some).map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))
}

fn parse_optional_i32_list(
    params: &FxHashMap<String, String>,
    key: &str,
) -> Result<Option<Vec<i32>>, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };

    let mut parsed = Vec::new();
    for value in raw.split(',').map(str::trim).filter(|value| !value.is_empty()) {
        let parsed_value = value
            .parse::<i32>()
            .map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))?;
        if !parsed.contains(&parsed_value) {
            parsed.push(parsed_value);
        }
    }

    if parsed.is_empty() {
        return Err(ApiError::bad_request(format!("Invalid {key}")));
    }

    Ok(Some(parsed))
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashMap;

    use super::{parse_kind_request, parse_level_request};

    #[test]
    fn parse_level_request_accepts_kind_and_comma_separated_levels() {
        let params = FxHashMap::from_iter([
            ("kind".to_string(), "38".to_string()),
            ("level".to_string(), "38, 39,38".to_string()),
        ]);

        let request = parse_level_request(&params).expect("request should parse");

        assert_eq!(request.kind, Some(38));
        assert_eq!(request.levels, Some(vec![38, 39]));
        assert_eq!(
            request.filter(),
            mongodb::bson::doc! { "kind": 38, "level": { "$in": [38, 39] } }
        );
    }

    #[test]
    fn parse_kind_request_rejects_invalid_kind() {
        let params = FxHashMap::from_iter([("kind".to_string(), "abc".to_string())]);

        parse_kind_request(&params).expect_err("input should be rejected");
    }
}

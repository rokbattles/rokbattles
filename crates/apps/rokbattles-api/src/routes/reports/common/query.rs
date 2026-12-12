use rustc_hash::FxHashMap;

use crate::error::ApiError;

pub(crate) fn parse_optional_i64(
    value: Option<&str>,
    error_message: &'static str,
) -> Result<Option<i64>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };

    value.parse::<i64>().map(Some).map_err(|_error| ApiError::bad_request(error_message))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommanderPair {
    pub primary: Option<i64>,
    pub secondary: Option<i64>,
}

pub(crate) fn parse_report_cursors(
    params: &FxHashMap<String, String>,
) -> Result<(Option<i64>, Option<i64>), ApiError> {
    let before_cursor =
        parse_optional_i64(params.get("before").map(String::as_str), "Invalid before cursor")?;
    let after_cursor = if before_cursor.is_some() {
        None
    } else {
        parse_optional_i64(params.get("after").map(String::as_str), "Invalid after cursor")?
    };
    Ok((before_cursor, after_cursor))
}

pub(crate) fn parse_commander_pair(
    params: &FxHashMap<String, String>,
) -> Result<Option<CommanderPair>, ApiError> {
    let primary =
        parse_optional_i64(params.get("pc").map(String::as_str), "Invalid primary commander id")?;
    let secondary =
        parse_optional_i64(params.get("sc").map(String::as_str), "Invalid secondary commander id")?;
    if primary.is_some_and(|id| id <= 0) || secondary.is_some_and(|id| id <= 0) {
        return Err(ApiError::bad_request("Invalid commander id"));
    }
    if primary.is_some() && primary == secondary {
        return Err(ApiError::bad_request("Choose two different commanders"));
    }
    Ok((primary.is_some() || secondary.is_some()).then_some(CommanderPair { primary, secondary }))
}

#[cfg(test)]
mod tests {
    use super::parse_optional_i64;

    #[test]
    fn parses_i64_and_none() {
        assert_eq!(parse_optional_i64(Some("42"), "bad value").expect("should parse"), Some(42));
        assert_eq!(parse_optional_i64(None, "bad value").expect("should parse"), None);
    }

    #[test]
    fn rejects_invalid_numbers() {
        parse_optional_i64(Some("abc"), "bad value").expect_err("input should be rejected");
    }
}

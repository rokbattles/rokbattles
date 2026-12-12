use rustc_hash::FxHashMap;

use crate::{
    error::ApiError,
    routes::{
        governor::common::parse_governor_id_param,
        reports::common::query::{CommanderPair, parse_commander_pair, parse_report_cursors},
    },
};

#[derive(Debug, Default)]
pub(crate) struct DuelBattle2Request {
    pub before_cursor: Option<i64>,
    pub after_cursor: Option<i64>,
    pub receiver: Option<String>,
    pub player_id: Option<i64>,
    pub commanders: Option<CommanderPair>,
}

impl DuelBattle2Request {
    pub fn sort_direction(&self) -> i32 {
        if self.before_cursor.is_some() { 1 } else { -1 }
    }
}

pub(crate) fn parse_duelbattle2_request(
    params: &FxHashMap<String, String>,
    receiver: Option<String>,
) -> Result<DuelBattle2Request, ApiError> {
    let (before_cursor, after_cursor) = parse_report_cursors(params)?;
    // Personal lists are scoped by the authorized path, even on a copied public URL.
    let player_id = if receiver.is_none() {
        params.get("pid").map(|id| parse_governor_id_param(id)).transpose()?
    } else {
        None
    };
    Ok(DuelBattle2Request {
        before_cursor,
        after_cursor,
        receiver,
        player_id,
        commanders: parse_commander_pair(params)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(
        filters: &[(&str, &str)],
        receiver: Option<&str>,
    ) -> Result<DuelBattle2Request, ApiError> {
        let params =
            filters.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        parse_duelbattle2_request(&params, receiver.map(str::to_owned))
    }

    #[test]
    fn validates_cursors_and_prefers_before() {
        parse(&[("after", "bad")], None).expect_err("invalid cursor");
        let page = parse(&[("before", "100"), ("after", "bad")], None).unwrap();
        assert_eq!((page.before_cursor, page.after_cursor), (Some(100), None));
    }

    #[test]
    fn public_duels_accept_a_governor_and_an_ordered_pair() {
        let page = parse(&[("pid", "123"), ("pc", "103"), ("sc", "539")], None).unwrap();
        assert_eq!(page.player_id, Some(123));
        assert_eq!(page.receiver, None);
        assert_eq!(
            page.commanders,
            Some(CommanderPair { primary: Some(103), secondary: Some(539) })
        );
        for field in ["pc", "sc", "pid"] {
            for invalid in ["", "0", "-1", "invalid"] {
                parse(&[(field, invalid)], None).expect_err("invalid ID");
            }
        }
    }

    #[test]
    fn personal_duels_ignore_governor_parameters_and_accept_individual_slots() {
        let page = parse(&[("receiver", "999"), ("pid", "456"), ("pc", "103")], Some("player_123"))
            .unwrap();
        assert_eq!(page.receiver.as_deref(), Some("player_123"));
        assert_eq!(page.player_id, None);
        assert_eq!(page.commanders, Some(CommanderPair { primary: Some(103), secondary: None }));
        let page = parse(&[("sc", "539")], Some("player_123")).unwrap();
        assert_eq!(page.commanders, Some(CommanderPair { primary: None, secondary: Some(539) }));
    }

    #[test]
    fn rejects_duplicate_commanders_in_both_lists() {
        for receiver in [None, Some("player_123")] {
            parse(&[("pc", "103"), ("sc", "103")], receiver).expect_err("duplicate commander");
        }
    }
}

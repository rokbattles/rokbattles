//! Time-ordered partial indexes for public and personal battle feeds.

use mongodb::{
    IndexModel,
    bson::{Document, doc},
    options::IndexOptions,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EarlyKvkSeason {
    One,
    Two,
    Three,
}

impl EarlyKvkSeason {
    pub(crate) const fn base(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
            Self::Three => "3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BattleListIndex {
    Pvp,
    ReceiverPvp,
    EarlyKvk(EarlyKvkSeason),
    Ark,
    Home,
    Strife,
    Rally,
    Garrison,
    Building,
    OpponentPrimary,
    OpponentSecondary,
    OpponentPair,
}

/// A narrow index range containing the base season and its dotted variants.
/// In binary order '/' follows '.', so season 1 excludes '100'. The list
/// query additionally checks the exact format of the season.
pub(crate) fn season_range(base: &str) -> Document {
    doc! { "$gte": base, "$lt": format!("{base}/") }
}

pub(crate) fn home_roles() -> Vec<Document> {
    vec![
        doc! { "metadata.mail_role": { "$lt": "dungeon" } },
        doc! { "metadata.mail_role": { "$gt": "dungeon" } },
    ]
}

impl BattleListIndex {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Pvp => "battle_time_pvp",
            Self::ReceiverPvp => "receiver_time_pvp",
            Self::EarlyKvk(EarlyKvkSeason::One) => "battle_time_kvk_1_pvp",
            Self::EarlyKvk(EarlyKvkSeason::Two) => "battle_time_kvk_2_pvp",
            Self::EarlyKvk(EarlyKvkSeason::Three) => "battle_time_kvk_3_pvp",
            Self::Ark => "battle_ark_time_session",
            Self::Home => "battle_time_home_pvp",
            // Keep the existing index name on upgrades.
            Self::Strife => "metadata.mail_time_-1_sender.supreme_strife.battle_id_1",
            Self::Rally => "battle_time_rally_pvp",
            Self::Garrison => "battle_time_garrison_pvp",
            Self::Building => "battle_time_building_pvp",
            Self::OpponentPrimary => "battle_opponent_primary_time_pvp",
            Self::OpponentSecondary => "battle_opponent_secondary_time_pvp",
            Self::OpponentPair => "battle_opponent_pair_time_pvp",
        }
    }

    pub(crate) const fn is_combat_role(self) -> bool {
        matches!(self, Self::Rally | Self::Garrison | Self::Building)
    }

    fn keys(self) -> Document {
        // Scalar indexes can check session and season regexes before fetching
        // the battle. Keep opponent arrays off the general feed and Ark indexes.
        match self {
            Self::Pvp => doc! {
                "metadata.mail_time": -1,
                "metadata.kvk": 1,
                "sender.server_season": 1,
            },
            Self::Ark => doc! {
                "metadata.mail_role": 1,
                "metadata.mail_time": -1,
                "sender.session": 1,
                "sender.commanders.primary.id": 1,
                "sender.commanders.secondary.id": 1,
            },
            Self::Strife => doc! {
                "metadata.mail_time": -1,
                "sender.supreme_strife.battle_id": 1,
            },
            // Each branch binds one or both slots on a single march. Put time
            // immediately after those slots to merge with the ordered sender scan.
            Self::OpponentPrimary | Self::OpponentSecondary | Self::OpponentPair => {
                let mut keys = Document::new();
                if self != Self::OpponentSecondary {
                    keys.insert("opponents.commanders.primary.id", 1);
                }
                if self != Self::OpponentPrimary {
                    keys.insert("opponents.commanders.secondary.id", 1);
                }
                keys.extend(doc! {
                    "metadata.mail_time": -1,
                    "metadata.kvk": 1,
                    "sender.server_season": 1,
                });
                keys
            }
            Self::Home
            | Self::EarlyKvk(_)
            | Self::Rally
            | Self::Garrison
            | Self::Building
            | Self::ReceiverPvp => {
                let mut keys = Document::new();
                if self == Self::ReceiverPvp {
                    keys.insert("metadata.mail_receiver", 1);
                }
                keys.insert("metadata.mail_time", -1);
                // Keep scalar predicates ahead of the multikey opponent fields.
                // Otherwise even a simple map filter can scan every opponent.
                if self.is_combat_role() || self == Self::ReceiverPvp {
                    keys.extend(doc! {
                        "metadata.kvk": 1,
                        "metadata.mail_role": 1,
                        "sender.server_season": 1,
                    });
                }
                if self == Self::Building {
                    keys.extend(doc! {
                        "sender.alliance_building_id": 1,
                        "opponents.alliance_building_id": 1,
                    });
                }
                keys.extend(doc! {
                    "sender.commanders.primary.id": 1,
                    "sender.commanders.secondary.id": 1,
                    "opponents.commanders.primary.id": 1,
                    "opponents.commanders.secondary.id": 1,
                });
                keys
            }
        }
    }

    fn partial_filter(self) -> Document {
        let mut filter = doc! { "opponents.player_id": { "$gt": 0 } };
        let candidates = match self {
            Self::Pvp
            | Self::ReceiverPvp
            | Self::OpponentPair
            | Self::OpponentPrimary
            | Self::OpponentSecondary => {
                return filter;
            }
            // The time key leads each scan. A separate partial range per season
            // keeps rare or empty searches from scanning the other two seasons.
            Self::EarlyKvk(season) => {
                filter.insert("metadata.kvk", true);
                filter.insert("sender.server_season", season_range(season.base()));
                return filter;
            }
            Self::Ark => return doc! { "metadata.mail_role": "dungeon" },
            Self::Home => {
                filter.insert("metadata.kvk", false);
                home_roles()
            }
            Self::Strife => {
                return doc! {
                    "sender.supreme_strife.battle_id": { "$gt": "" },
                    "sender.supreme_strife.team_id": { "$gt": 0 },
                };
            }
            Self::Rally => vec![doc! { "sender.rally": true }, doc! { "opponents.rally": true }],
            Self::Garrison | Self::Building => {
                let mut buildings = vec![
                    doc! { "sender.alliance_building_id": { "$gt": 0 } },
                    doc! { "opponents.alliance_building_id": { "$gt": 0 } },
                ];
                if self == Self::Garrison {
                    buildings.extend([
                        doc! { "sender.structure_id": { "$gt": 0 } },
                        doc! { "opponents.structure_id": { "$gt": 0 } },
                    ]);
                }
                buildings
            }
        };
        filter.insert("$or", candidates);
        filter
    }

    pub(super) fn models() -> impl Iterator<Item = IndexModel> {
        [
            Self::Pvp,
            Self::ReceiverPvp,
            Self::EarlyKvk(EarlyKvkSeason::One),
            Self::EarlyKvk(EarlyKvkSeason::Two),
            Self::EarlyKvk(EarlyKvkSeason::Three),
            Self::Ark,
            Self::Home,
            Self::Strife,
            Self::Rally,
            Self::Garrison,
            Self::Building,
            Self::OpponentPrimary,
            Self::OpponentSecondary,
            Self::OpponentPair,
        ]
        .into_iter()
        .map(|index| {
            IndexModel::builder()
                .keys(index.keys())
                .options(
                    IndexOptions::builder()
                        .name(index.name().to_owned())
                        .partial_filter_expression(index.partial_filter())
                        .build(),
                )
                .build()
        })
    }
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashMap;

    use super::*;

    #[test]
    fn feed_indexes_sort_by_time_after_the_equality_keys() {
        use BattleListIndex::*;

        let mut keys_by_name = FxHashMap::default();
        for model in BattleListIndex::models() {
            let options = model.options.expect("feed index options");
            let name = options.name.expect("stable name for query hints");
            assert!(options.partial_filter_expression.is_some(), "{name} must be partial");
            assert!(keys_by_name.insert(name, model.keys).is_none(), "duplicate index name");
        }

        let primary = "opponents.commanders.primary.id";
        let secondary = "opponents.commanders.secondary.id";
        for (index, prefix) in [
            (Pvp, &[][..]),
            (ReceiverPvp, &["metadata.mail_receiver"]),
            (EarlyKvk(EarlyKvkSeason::One), &[]),
            (EarlyKvk(EarlyKvkSeason::Two), &[]),
            (EarlyKvk(EarlyKvkSeason::Three), &[]),
            (Ark, &["metadata.mail_role"]),
            (Home, &[]),
            (Strife, &[]),
            (Rally, &[]),
            (Garrison, &[]),
            (Building, &[]),
            (OpponentPrimary, &[primary]),
            (OpponentSecondary, &[secondary]),
            (OpponentPair, &[primary, secondary]),
        ] {
            let keys = &keys_by_name[index.name()];
            let before_time: Vec<_> =
                keys.keys().take_while(|key| *key != "metadata.mail_time").collect();
            assert_eq!(before_time, prefix, "{index:?}");
            assert_eq!(keys.get_i32("metadata.mail_time").unwrap(), -1, "{index:?}");
        }
    }

    #[test]
    fn early_season_indexes_cover_one_season_and_its_dotted_variants() {
        for (season, base, end) in [
            (EarlyKvkSeason::One, "1", "1/"),
            (EarlyKvkSeason::Two, "2", "2/"),
            (EarlyKvkSeason::Three, "3", "3/"),
        ] {
            assert_eq!(
                BattleListIndex::EarlyKvk(season).partial_filter(),
                doc! {
                    "opponents.player_id": { "$gt": 0 },
                    "metadata.kvk": true,
                    "sender.server_season": { "$gte": base, "$lt": end },
                }
            );
        }
    }

    #[test]
    fn role_indexes_include_both_sides_and_only_garrison_includes_other_structures() {
        let buildings = [
            doc! { "sender.alliance_building_id": { "$gt": 0 } },
            doc! { "opponents.alliance_building_id": { "$gt": 0 } },
        ];
        let roles = [
            (
                BattleListIndex::Rally,
                vec![doc! { "sender.rally": true }, doc! { "opponents.rally": true }],
            ),
            (BattleListIndex::Building, buildings.to_vec()),
            (
                BattleListIndex::Garrison,
                vec![
                    buildings[0].clone(),
                    buildings[1].clone(),
                    doc! { "sender.structure_id": { "$gt": 0 } },
                    doc! { "opponents.structure_id": { "$gt": 0 } },
                ],
            ),
        ];

        for (index, candidates) in roles {
            assert_eq!(
                index.partial_filter(),
                doc! { "opponents.player_id": { "$gt": 0 }, "$or": candidates },
                "{index:?}"
            );
        }
    }
}

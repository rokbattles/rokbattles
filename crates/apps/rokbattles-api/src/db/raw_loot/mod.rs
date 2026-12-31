//! Query projections shared by personal loot, public statistics and the KDMT feeds.
//! Only the fields needed for each read leave MongoDB. No derived mail is stored.

use mongodb::bson::{Bson, Document, doc};
use rokbattles_bson::bson_to_i64_loose;

mod fort;
mod karuak;
mod templates;

/// The four reward layouts in the raw non-Battle collections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootSource {
    Fort,
    Kahar,
    Npc,
    Karuak,
}

impl LootSource {
    /// Restrict the shared System collection and exclude non-GVE event mail.
    pub fn filter(self) -> Document {
        match self {
            Self::Fort => doc! {
                "body.subType": { "$in": [11, "11"] },
                "body.subParam": { "$in": [1, 3, 4, "1", "3", "4"] },
            },
            Self::Kahar => doc! {
                "body.subType": { "$in": [29, "29"] },
                "body.subParam": { "$in": [11, 15, "11", "15"] },
            },
            Self::Karuak => {
                doc! { "body.content.EventName": { "$regex": "^GVE$", "$options": "i" } }
            }
            Self::Npc => Document::new(),
        }
    }

    /// Statistics need all participants to identify copies of the same rally.
    pub fn projection(self) -> Document {
        self.fields(None, false)
    }

    pub(crate) fn personal_projection(self, player_id: i64) -> Document {
        self.fields(Some(player_id), false)
    }

    pub(crate) fn feed_projection(self, player_id: i64) -> Document {
        self.fields(Some(player_id), true)
    }

    fn fields(self, player_id: Option<i64>, export: bool) -> Document {
        let mut fields = doc! {
            "_id": i32::from(export),
            "metadata.mail_time": "$time",
        };
        if export {
            fields.extend(feed_metadata());
        }
        match self {
            Self::Fort => {
                fields.extend(doc! {
                    "body.sub_param": "$body.subParam",
                    "body.target_name": "$body.targetName",
                    "text": "$body.content",
                    "rewards": attachment_rewards(),
                });
                if export {
                    fields.extend(doc! {
                        "body.sub_type": { "$literal": 11 },
                        "body.pos.x": "$body.position.X",
                        "body.pos.y": "$body.position.Y",
                    });
                }
            }
            Self::Kahar => {
                fields.insert("loot", attachment_rewards());
            }
            Self::Npc | Self::Karuak => {
                let mut participants = array_or_null("$body.content.infos");
                if let Some(id) = player_id {
                    participants = doc! { "$filter": {
                        "input": participants, "as": "p", "cond": { "$eq": ["$$p.playerId", id] },
                    } };
                }
                let mut participant = doc! {
                    "player_id": "$$p.playerId",
                    "loot": rewards(array_or_null("$$p.loots")),
                };
                if export {
                    participant.extend(doc! { "player_name": "$$p.name", "avatar": "$$p.avatar" });
                }
                if player_id.is_none() {
                    fields.insert("metadata.server_id", "$serverId");
                }
                if self == Self::Npc {
                    fields.insert("npc.type", "$body.content.npcType");
                    if export || player_id.is_none() {
                        fields.extend(doc! {
                            "npc.level": "$body.content.npcLevel",
                            "npc.location.x": "$body.content.pos.x",
                            "npc.location.y": "$body.content.pos.y",
                        });
                        participant.insert("damage_rate", "$$p.damageRate");
                    }
                } else {
                    fields.insert("subtitle", "$body.content.subTitle");
                }
                fields.insert(
                    "participants",
                    doc! { "$map": {
                        "input": participants, "as": "p", "in": participant,
                    } },
                );
            }
        }
        fields
    }

    /// Only localized text needs interpretation outside Mongo. Unknown GVE bosses
    /// are skipped. An unknown fort template leaves the level and tier absent.
    pub fn resolve(self, mut row: Document) -> Option<Document> {
        match self {
            Self::Fort => {
                let text = row.remove("text");
                let body = row.get_document_mut("body").ok()?;
                let param = bson_to_i64_loose(body.get("sub_param")?)?;
                body.insert("sub_param", param);
                let name = body.get_str("target_name").ok()?;
                if let Some(Bson::String(text)) = text
                    && let Some(details) = fort::extract_content_params(&text, param, name)
                {
                    body.insert("content", doc! {
                        "percentage": details.percentage, "tier": details.tier, "level": details.level,
                    });
                }
            }
            Self::Karuak => {
                let id = karuak::boss_id(row.remove("subtitle")?.as_str()?)?;
                row.insert("boss", doc! { "id": id });
            }
            _ => {}
        }
        Some(row)
    }
}

/// Whitelist metadata for the partner feed. Never include the entire raw mail.
pub(crate) fn feed_metadata() -> Document {
    doc! {
        "metadata.mail_id": "$id",
        "metadata.mail_time": "$time",
        "metadata.mail_receiver": "$receiver",
        "metadata.server_id": "$serverId",
    }
}

fn array_or_null(field: &str) -> Document {
    doc! { "$cond": [{ "$isArray": field }, field, null] }
}

fn rewards(input: Document) -> Document {
    doc! { "$map": {
        "input": input,
        "as": "item",
        "in": { "type": "$$item.Type", "sub_type": "$$item.SubType", "value": "$$item.Value" },
    } }
}

// Preserve every attachment and slot in order, including empty slots and duplicates.
fn attachment_rewards() -> Document {
    rewards(doc! { "$reduce": {
        "input": array_or_null("$attachments"),
        "initialValue": [],
        "in": { "$concatArrays": ["$$value", array_or_null("$$this.loot")] },
    } })
}

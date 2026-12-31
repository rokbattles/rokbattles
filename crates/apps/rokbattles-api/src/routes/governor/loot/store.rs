use futures::TryStreamExt;
use mongodb::{
    Collection,
    bson::{self, Bson, Document, doc},
};
use serde::{Deserialize, de::DeserializeOwned};

use super::query::{BarbarianLootNpc, FortLootNpc};
use crate::{
    db::{ReportsStore, battle_loot, raw_loot::LootSource},
    error::ApiError,
};

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct MailMetadataDocument {
    #[serde(default)]
    pub mail_time: Option<Bson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct LootEntryDocument {
    #[serde(default, rename = "type")]
    pub reward_type: Option<Bson>,
    #[serde(default)]
    pub sub_type: Option<Bson>,
    #[serde(default)]
    pub value: Option<Bson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BattleNpcDocument {
    #[serde(default, rename = "type")]
    pub npc_type: Option<Bson>,
    #[serde(default)]
    pub b_type: Option<Bson>,
    #[serde(default)]
    pub experience: Option<Bson>,
    #[serde(default)]
    pub loot: Option<Vec<LootEntryDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BattleOpponentDocument {
    #[serde(default)]
    pub player_id: Option<Bson>,
    #[serde(default)]
    pub start_tick: Option<Bson>,
    #[serde(default)]
    pub npc: Option<BattleNpcDocument>,
    #[serde(default)]
    pub battle_results: Option<BattleResultsDocument>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BattleResultsDocument {
    #[serde(default)]
    pub opponent: Option<BattleResultDocument>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BattleResultDocument {
    #[serde(default)]
    pub remaining: Option<Bson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BattleMailDocument {
    #[serde(default)]
    pub metadata: Option<MailMetadataDocument>,
    #[serde(default)]
    pub opponents: Option<Vec<BattleOpponentDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BarbarianFortMailDocument {
    #[serde(default)]
    pub metadata: Option<MailMetadataDocument>,
    #[serde(default)]
    pub body: Option<BarbarianFortBodyDocument>,
    #[serde(default)]
    pub rewards: Option<Vec<LootEntryDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BarbarianFortBodyDocument {
    #[serde(default)]
    pub sub_param: Option<Bson>,
    #[serde(default)]
    pub content: Option<BarbarianFortContentDocument>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BarbarianFortContentDocument {
    #[serde(default)]
    pub level: Option<Bson>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BaulurParticipantDocument {
    #[serde(default)]
    pub player_id: Option<Bson>,
    #[serde(default)]
    pub loot: Option<Vec<LootEntryDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BaulurMailDocument {
    #[serde(default)]
    pub metadata: Option<MailMetadataDocument>,
    #[serde(default)]
    pub npc: Option<BaulurNpcDocument>,
    #[serde(default)]
    pub participants: Option<Vec<BaulurParticipantDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct KaharTreasureMailDocument {
    #[serde(default)]
    pub metadata: Option<MailMetadataDocument>,
    #[serde(default)]
    pub loot: Option<Vec<LootEntryDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct KaruakCeremonyMailDocument {
    #[serde(default)]
    pub metadata: Option<MailMetadataDocument>,
    #[serde(default)]
    pub participants: Option<Vec<BaulurParticipantDocument>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct BaulurNpcDocument {
    #[serde(default, rename = "type")]
    pub npc_type: Option<Bson>,
}

pub(crate) async fn fetch_battle_loot(
    store: &ReportsStore,
    mail_receiver: &str,
    time_match: &Document,
    npc: BarbarianLootNpc,
) -> Result<Vec<BattleMailDocument>, ApiError> {
    let opponent = match npc {
        BarbarianLootNpc::Barbarians => doc! { "npc.b_type": 1 },
        BarbarianLootNpc::Marauders => doc! { "npc.b_type": 15, "npc.type": { "$in": [99, 100] } },
    };
    store
        .raw_battle_collection()
        .aggregate(battle_loot::pipeline(opponent, Some((mail_receiver, time_match))))
        .with_type::<BattleMailDocument>()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .try_collect()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))
}

pub(super) async fn fetch_fort_mails(
    store: &ReportsStore,
    governor_id: i64,
    time_match: &Document,
    npc: FortLootNpc,
) -> Result<Vec<BarbarianFortMailDocument>, ApiError> {
    let params = match npc {
        FortLootNpc::BarbarianForts => doc! { "body.subParam": { "$in": [1, 4, "1", "4"] } },
        FortLootNpc::MarauderEncampments => doc! { "body.subParam": { "$in": [3, "3"] } },
    };
    // Level is in the localized text. The aggregator filters it after parsing.
    fetch_personal(
        store.system_collection(),
        LootSource::Fort,
        governor_id,
        time_match,
        params,
        None,
    )
    .await
}

pub(super) async fn fetch_npc_mails(
    collection: &Collection<Document>,
    governor_id: i64,
    npc_type: i64,
    time_match: &Document,
) -> Result<Vec<BaulurMailDocument>, ApiError> {
    fetch_personal(
        collection,
        LootSource::Npc,
        governor_id,
        time_match,
        doc! { "body.content.npcType": npc_type },
        None,
    )
    .await
}

pub(super) async fn fetch_kahar_treasure_mails(
    store: &ReportsStore,
    governor_id: i64,
    time_match: &Document,
) -> Result<Vec<KaharTreasureMailDocument>, ApiError> {
    fetch_personal(
        store.system_collection(),
        LootSource::Kahar,
        governor_id,
        time_match,
        Document::new(),
        None,
    )
    .await
}

pub(super) async fn fetch_karuak_ceremony_mails(
    store: &ReportsStore,
    governor_id: i64,
    boss_id: i64,
    time_match: &Document,
) -> Result<Vec<KaruakCeremonyMailDocument>, ApiError> {
    fetch_personal(
        store.event_member_loot_report_collection(),
        LootSource::Karuak,
        governor_id,
        time_match,
        Document::new(),
        Some(boss_id),
    )
    .await
}

async fn fetch_personal<T: DeserializeOwned>(
    collection: &Collection<Document>,
    source: LootSource,
    governor_id: i64,
    time_match: &Document,
    extra: Document,
    boss_id: Option<i64>,
) -> Result<Vec<T>, ApiError> {
    let mut filter = source.filter();
    filter.extend(extra);
    filter.insert("receiver", format!("player_{governor_id}"));
    filter.extend(time_match.clone());
    if matches!(source, LootSource::Npc | LootSource::Karuak) {
        filter.insert("body.content.infos.playerId", governor_id);
    }

    let mut cursor = collection
        .find(filter)
        .projection(source.personal_projection(governor_id))
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let mut mails = Vec::new();
    while let Some(row) = cursor.try_next().await.map_err(|e| ApiError::internal(e.to_string()))? {
        let Some(row) = source.resolve(row) else { continue };
        if let Some(id) = boss_id
            && rokbattles_bson::nested_i64_exact(&row, &["boss", "id"]) != Some(id)
        {
            continue;
        }
        mails.push(bson::from_document(row).map_err(|e| ApiError::internal(e.to_string()))?);
    }
    Ok(mails)
}

#[cfg(test)]
mod tests {
    use mongodb::{Client, bson::oid::ObjectId};

    use super::*;
    use crate::routes::governor::{
        date_range::GovernorDateRange,
        loot::{
            aggregate::*,
            query::{BaulurLootNpc, FortLootRequest, LoharTrialLootRequest},
        },
    };

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn personal_loot_respects_receiver_time_subtypes_and_reward_slots() {
        let client =
            Client::with_uri_str(std::env::var("MONGODB_TEST_URI").unwrap()).await.unwrap();
        let db = client.database(&format!("personal_loot_{}", ObjectId::new()));
        let result = tokio::spawn(check_loot(ReportsStore::new(db.clone()))).await;
        db.drop().await.unwrap();
        result.unwrap();
    }

    async fn check_loot(store: ReportsStore) {
        const PLAYER: i64 = 71_738_515;
        let range = GovernorDateRange {
            start_millis: 1_767_225_600_000,
            end_millis: 1_798_761_600_000,
            start: "2026-01-01".into(),
            end: "2026-12-31".into(),
        };
        let time = range.build_raw_mail_time_match();
        let sample = |name: &str| -> Document {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../../samples/{name}.json"));
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        };
        let mut kahar = sample("System/Persistent.Mail.22165348178347040031");
        kahar.insert("body", doc! { "subType": "29", "subParam": "11" });
        kahar
            .get_array_mut("attachments")
            .unwrap()
            .push(Bson::Document(doc! { "loot": [{ "Type": 2, "SubType": 94, "Value": 2 }] }));
        let mut end = kahar.clone();
        end.insert("time", range.end_millis * 1000);
        let mut other = kahar.clone();
        other.insert("receiver", "player_1");
        store
            .system_collection()
            .insert_many([
                kahar,
                other,
                end,
                sample("System/Persistent.Mail.87880577177133732531"),
                sample("System/Persistent.Mail.54530305177357763431"),
            ])
            .await
            .unwrap();

        let mails = fetch_kahar_treasure_mails(&store, PLAYER, &time).await.unwrap();
        let groups = aggregate_personal_kahar_treasure_loot(mails, &range);
        assert_eq!((groups[0].reports, groups[0].loot_total, groups[0].ap_used), (1, 45_012, 200));
        let repeated = groups[0].rewards.iter().find(|item| item.sub_type == 94).unwrap();
        assert_eq!((repeated.count, repeated.total), (2, 3));

        for (npc, level, amount) in
            [(FortLootNpc::BarbarianForts, 10, 150), (FortLootNpc::MarauderEncampments, 11, 3431)]
        {
            let mails = fetch_fort_mails(&store, PLAYER, &time, npc).await.unwrap();
            assert_eq!(mails.len(), 1);
            let request = FortLootRequest { range: range.clone(), level: Some(level), npc };
            let groups = aggregate_personal_fort_loot(mails, &request);
            assert_eq!((groups[0].reports, groups[0].loot_total), (1, amount));
        }

        let baulur = store.barcanyonkillboss_collection();
        baulur
            .insert_one(sample("BarCanyonKillBoss/Persistent.Mail.21162669176948646831"))
            .await
            .unwrap();
        let mails = fetch_npc_mails(baulur, PLAYER, 102_000_055, &time).await.unwrap();
        assert_eq!(mails[0].participants.as_ref().unwrap().len(), 1);
        let groups =
            aggregate_personal_baulur_loot(mails, PLAYER, BaulurLootNpc::IronhandBaulur, &range);
        assert_eq!(groups[0].loot_total, 5);
        assert!(fetch_npc_mails(baulur, PLAYER, 102_000_063, &time).await.unwrap().is_empty());

        let lohar = store.kill_elite_bar_report_collection();
        lohar
            .insert_one(sample("KillEliteBarReport/Persistent.Mail.58081597179130534931"))
            .await
            .unwrap();
        let mails = fetch_npc_mails(lohar, PLAYER, 111, &time).await.unwrap();
        let request = LoharTrialLootRequest { range: range.clone(), npc_id: 111 };
        let groups = aggregate_personal_lohar_trial_loot(mails, PLAYER, &request);
        assert_eq!((groups[0].loot_total, groups[0].ap_used), (8, 150));

        let event = sample("EventMemberLootReport/Persistent.Mail.28722408178369207531");
        store.event_member_loot_report_collection().insert_one(event).await.unwrap();
        let mails = fetch_karuak_ceremony_mails(&store, PLAYER, 30001, &time).await.unwrap();
        let groups = aggregate_personal_karuak_ceremony_loot(mails, PLAYER, &range);
        assert_eq!(groups[0].loot_total, 9);
        assert!(
            fetch_karuak_ceremony_mails(&store, PLAYER, 30002, &time).await.unwrap().is_empty()
        );
    }
}

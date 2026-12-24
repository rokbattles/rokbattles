//! Compare the same section extractors on the calling thread and on the
//! SDK's four scoped threads. This is a local experiment for JSON inputs.
//! Run the timing test with --release --ignored --nocapture.

use std::{hint::black_box, time::Instant};

use rokbattles_mail_sdk::Extractor;
use serde_json::json;

use super::*;

// Only the experiment uses this path. The four fixed names are unique. This
// compares normal results and extractor errors, not worker panic handling.
fn inline(input: &Value) -> Result<ProcessedMail, ProcessError> {
    let extractors: [&dyn Extractor; 4] = [
        &metadata::MetadataExtractor,
        &sender::SenderExtractor,
        &opponent::OpponentExtractor,
        &battle_results::BattleResultsExtractor,
    ];
    let mut mail = ProcessedMail::new();
    for extractor in extractors {
        let section = extractor.section();
        let output = extractor
            .extract(input)
            .map_err(|source| ProcessError::ExtractorFailed { section, source })?;
        if mail.insert(section, output).is_some() {
            return Err(ProcessError::DuplicateSection { section });
        }
    }
    Ok(mail)
}

fn duel(buffs: usize) -> Value {
    let hero = |id| {
        json!({
            "HeroId": id, "Awaked": false, "HeroLevel": 50, "Star": 5,
            "Skills": [{"SkillId": 42, "Level": 3}]
        })
    };
    let player = |id| {
        json!({
            "PlayerId": id, "PlayerName": format!("Test {id}"), "Abbr": "ABC", "DuelTeamId": id,
            "PlayerAvatar": {"avatar": "avatar", "avatarFrame": "null"},
            "IsWin": id == 42, "KillScore": 90, "LosePower": 20, "UnitTotal": 100,
            "UnitHurt": 10, "UnitBadHurt": 7, "UnitDead": 3, "UnitReturn": 80,
            "Heroes": {
                "MainHero": hero(10), "AssistHero": hero(20),
                "Buffs": (0..buffs).map(|i| json!({"BuffId": i, "BuffValue": 1.25})).collect::<Vec<_>>(),
            }
        })
    };
    json!({
        "type": "DuelBattle2", "id": "mail-1", "time": 100, "serverId": 1234,
        "receiver": "player_42", "body": {"detail": {"AtkPlayer": player(42), "DefPlayer": player(99)}}
    })
}

#[test]
fn inline_sections_match_scoped_results_and_first_error() {
    for buffs in [0, 1, 64] {
        let input = duel(buffs);
        assert_eq!(inline(&input).expect("inline"), process(&input).expect("scoped"));
    }

    // Break sections in reverse registration order, keeping the earlier errors.
    let mut input = duel(1);
    for (path, expected) in [
        ("/body/detail/AtkPlayer/IsWin", "battle_results"),
        ("/body/detail/DefPlayer/PlayerId", "opponent"),
        ("/body/detail/AtkPlayer/Heroes", "sender"),
        ("/time", "metadata"),
    ] {
        *input.pointer_mut(path).expect("fixture field") = Value::Null;
        let failure = |result: Result<ProcessedMail, ProcessError>| {
            let ProcessError::ExtractorFailed { section, source } =
                result.expect_err("invalid field")
            else {
                return None;
            };
            Some((section, source))
        };
        let reference = failure(process(&input)).expect("scoped error");
        assert_eq!(reference.0, expected);
        assert_eq!(failure(inline(&input)), Some(reference));
    }
}

#[test]
#[ignore = "local timing comparison, run with --release --ignored --nocapture"]
fn compare_duel_section_scheduling() {
    const ROUNDS: u32 = 2_000;
    for buffs in [1, 64] {
        let input = duel(buffs);
        let expected = process(&input).expect("scoped");
        // Reusing the processor isolates construction from per-call scheduling.
        let cached = processor();
        let reuse = |value: &Value| cached.process(value);
        type Run<'a> = &'a dyn Fn(&Value) -> Result<ProcessedMail, ProcessError>;
        let paths: [(&str, Run<'_>); 3] =
            [("scoped", &process), ("cached scoped", &reuse), ("inline", &inline)];
        for (name, run) in paths {
            assert_eq!(run(&input).expect("warmup"), expected);
            let start = Instant::now();
            for _ in 0..ROUNDS {
                black_box(run(black_box(&input)).expect("complete sections"));
            }
            eprintln!("{name}, {buffs} buffs per side, {:?} per round", start.elapsed() / ROUNDS);
        }
    }
}

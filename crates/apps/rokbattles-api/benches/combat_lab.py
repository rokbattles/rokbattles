"""Generated Combat Lab fixtures and diagnostics for loopback.py's disposable DB."""

from datetime import UTC, datetime

from bson import Int64

ROOT = "/v2/global/combat-lab"
GENERATION = datetime(2025, 1, 1, tzinfo=UTC)
CATEGORIES = ("damage", "rage", "assist", "sustainability", "trade", "consistency")


def pairing(db):
    collection = db.g_rok_prec_cmdr_pairings_v2
    key = {"p": 1, "s": 2, "g": GENERATION}
    summaries = [[0, 1, 10, 5, 42, 40, 7, 4, 1000, 800, 200, 20]]
    collection.insert_one({**key, "k": 0, "q": 0, "r": summaries})
    performance = [
        [Int64(i * 86400000), 1, 10, 42, 40, 7, 4, 1000, 800, 200, 20]
        for i in range(1024)
    ]
    loadouts = [
        [2, Int64(i // 8 * 86400000), 1, i % 8, 10, 1, 2, 7, [1000 + i, 9], [1, 9]]
        for i in range(8192)
    ]
    # Reverse insertion order to exercise both month and part ordering.
    for kind, rows in [(1, performance), (2, loadouts)]:
        for q in reversed(range(16)):
            size = len(rows) // 16
            collection.insert_one(
                {
                    **key,
                    "k": kind,
                    "m": q // 2,
                    "q": q % 2,
                    "v": rows[q * size : (q + 1) * size],
                }
            )

    def matches(body):
        return body.pop("armamentMaximums").get("10002") == 0.02 and body == {
            "generatedAtMs": int(GENERATION.timestamp() * 1000),
            "pairing": {"primaryCommanderId": 1, "secondaryCommanderId": 2},
            "drastc": None,
            "summaries": summaries,
            "performance": performance,
            "loadouts": loadouts,
        }

    return ROOT + "?primary=1&secondary=2", matches, 10


def rankings(db):
    documents, items = [], []
    for i in reversed(range(2048)):
        primary, secondary = 1 + i // 64, 101 + i % 64
        score = float(i % 11)
        confidence = float(i % 8)
        breakdown = {name: float((i + n) % 11) for n, name in enumerate(CATEGORIES)}
        documents.append(
            {
                "primary_commander_id": primary,
                "secondary_commander_id": secondary,
                "refreshed_at": GENERATION,
                "drastc": {
                    "overall": score,
                    "confidence": {
                        "score": confidence,
                        "unique_governors": 8,
                        "effective_governors": 6.5,
                    },
                    "breakdown": {
                        k: {"score": v, "value": 2.0, "p10": 1.0, "p90": 3.0}
                        for k, v in breakdown.items()
                    },
                },
            }
        )
        if confidence >= 4:
            items.append(
                {
                    "primaryCommanderId": primary,
                    "secondaryCommanderId": secondary,
                    "drastc": {
                        "overall": score,
                        "confidence": {
                            "score": confidence,
                            "uniqueGovernors": 8,
                            "effectiveGovernors": 6.5,
                        },
                        "breakdown": breakdown,
                    },
                }
            )
    db.g_rok_prec_drastc.insert_many(documents)
    items.sort(
        key=lambda x: (
            -x["drastc"]["overall"],
            x["primaryCommanderId"],
            x["secondaryCommanderId"],
        )
    )
    return (
        ROOT + "/rankings",
        {"items": items, "refreshedAt": "2025-01-01T00:00:00Z"},
        10,
    )


def explain(db):
    # Replay the router's actual query shape, without session or driver metadata.
    operations = list(db.system.profile.find({"op": {"$in": ["query", "getmore"]}}))
    print("Mongo reply bytes", sum(op["responseLength"] for op in operations))
    for op in operations:
        command = op["command"]
        if "find" not in command:
            continue
        fields = (
            "find",
            "filter",
            "sort",
            "projection",
            "limit",
            "singleBatch",
            "batchSize",
        )
        query = {key: command[key] for key in fields if key in command}
        stats = db.command("explain", query, verbosity="executionStats")[
            "executionStats"
        ]
        print(
            query["find"],
            op["planSummary"],
            "sort stage",
            op.get("hasSortStage", False),
            "keys",
            stats["totalKeysExamined"],
            "docs",
            stats["totalDocsExamined"],
            "returned",
            stats["nReturned"],
        )

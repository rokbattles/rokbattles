"""Linux loopback benchmark for the API binary. Run in a clean checkout without .env.

    cargo build --locked --profile server -p rokbattles-api
    # Requires mongod on PATH and pymongo 4 in a Python 3.11+ virtual environment.
    python3 crates/apps/rokbattles-api/benches/loopback.py target/server/rokbattles-api

Append --large-sheet to isolate the 8,192-row query and report peak API RSS.
Use --combat-lab pairing or --combat-lab rankings to isolate a Combat Lab route.
For these cases, capture one untimed request in the temporary MongoDB profiler
and report its query plans and response sizes before the timed runs.
Only generated fixtures are used. A temporary standalone mongod and a fresh API
process are launched on loopback. Times include the HTTP client and scheduling.
Process CPU includes driver CPU. Mongo read time sums server operation latencies
per HTTP request. These measurements overlap and cannot be subtracted to infer
driver/network wait. Compare multiple runs on an otherwise idle host.
"""

import argparse
import hashlib
import http.client
import json
import math
import os
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from statistics import median

import combat_lab
from pymongo import MongoClient

HOST = "127.0.0.1"
WORKERS = 4
KEYS = [f"K{i}" for i in range(128)]


def port():
    with socket.socket() as sock:
        sock.bind((HOST, 0))
        return sock.getsockname()[1]


@contextmanager
def child(args, **kwargs):
    with subprocess.Popen(args, stdout=subprocess.DEVNULL, **kwargs) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(15)
                except subprocess.TimeoutExpired:
                    process.kill()


def seed(db, rows):
    db.g_rok_game_lc.insert_many(
        [{"version": "bench", "key": k, "values": {"en": "test"}} for k in KEYS]
    )
    sheet = {"version": "bench", "sheet": "items"}
    db.g_rok_game_excel_sheets.insert_one({**sheet, "columns": []})
    db.g_rok_game_excel_rows.insert_many(
        [{**sheet, "ordinal": i, "data": row} for i, row in enumerate(rows)]
    )


def cpu_ms(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().split()
    return (int(fields[13]) + int(fields[14])) * 1000 / os.sysconf("SC_CLK_TCK")


def read_us(client):
    return client.admin.command("serverStatus")["opLatencies"]["reads"]["latency"]


def measure(client, api, address, path, expected, count):
    def worker(n):
        samples = []
        conn = http.client.HTTPConnection(HOST, address, timeout=10)
        try:
            for _ in range(n):
                start = time.perf_counter_ns()
                conn.request("GET", path)
                response = conn.getresponse()
                body = response.read()
                samples.append((time.perf_counter_ns() - start) / 1e6)
                if response.status != 200 or body != reference:
                    raise RuntimeError("unexpected API response")
            return samples
        finally:
            conn.close()

    conn = http.client.HTTPConnection(HOST, address, timeout=10)
    profile = path.startswith(combat_lab.ROOT)
    if profile:
        client.bench.command("profile", 2)
    try:
        conn.request("GET", path)
        response = conn.getresponse()
        reference = response.read()
    finally:
        conn.close()
        if profile:
            client.bench.command("profile", 0)
    if profile:
        combat_lab.explain(client.bench)
        print(
            "HTTP body bytes",
            len(reference),
            "SHA256",
            hashlib.sha256(reference).hexdigest(),
        )
    body = json.loads(reference)
    if response.status != 200 or not (
        expected(body) if callable(expected) else body == expected
    ):
        raise RuntimeError("fixture response mismatch")

    print(path.split("?")[0], "workers", WORKERS, "requests/run", WORKERS * count)
    mongo_pid = client.admin.command("serverStatus")["pid"]
    with ThreadPoolExecutor(WORKERS) as pool:
        list(pool.map(worker, [10] * WORKERS))
        for _ in range(5):
            db_start = read_us(client)
            mongo_start = cpu_ms(mongo_pid)
            cpu_start = cpu_ms(api.pid)
            start = time.perf_counter()
            results = list(pool.map(worker, [count] * WORKERS))
            elapsed = time.perf_counter() - start
            cpu = cpu_ms(api.pid) - cpu_start
            mongo_cpu = cpu_ms(mongo_pid) - mongo_start
            db = read_us(client) - db_start
            times = sorted(t for batch in results for t in batch)
            n = len(times)
            print(
                f"{n / elapsed:.1f} req/s  p50 {median(times):.3f} ms  "
                f"p95 {times[math.ceil(0.95 * n) - 1]:.3f} ms  "
                f"API CPU {cpu / n:.3f} ms/req  Mongo CPU {mongo_cpu / n:.3f} ms/req  "
                f"Mongo reads {db / 1000 / n:.3f} ms/req"
            )


def run(binary, client, db_port, cases):
    api_port = port()
    env = {
        "BIND_ADDR": f"{HOST}:{api_port}",
        "RATE_LIMIT_MODE": "local",
        "MONGODB_URI": f"mongodb://{HOST}:{db_port}/bench",
        "RUST_LOG": "warn",
        "OIDC_ISSUER": "",
        "KDMT_TOKEN": "",
        "PK_TOKEN": "",
        "DISCORD_CLIENT_ID": "fixture",
        "DISCORD_CLIENT_SECRET": "fixture",
        "DISCORD_REDIRECT_URI": "http://localhost/callback",
    }
    with child([binary], env=env) as api:
        for _ in range(300):
            if api.poll() is not None:
                raise RuntimeError("API exited before readiness")
            try:
                socket.create_connection((HOST, api_port), timeout=1).close()
                break
            except ConnectionRefusedError:
                time.sleep(0.05)
        else:
            raise TimeoutError("API did not start")
        for case in cases:
            measure(client, api, api_port, *case)
        for line in Path(f"/proc/{api.pid}/status").read_text().splitlines():
            if line.startswith("VmHWM:"):
                print("API peak RSS", line.split(":", 1)[1].strip())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--large-sheet", action="store_true")
    group.add_argument("--combat-lab", choices=["pairing", "rankings"])
    args = parser.parse_args()
    if (Path(__file__).resolve().parents[1] / ".env").exists():
        sys.exit("Supply one API binary and use a clean checkout without an API .env")
    size = 8192 if args.large_sheet else 512
    rows = [
        {"ID": i, "name": f"item-{i}", "values": list(range(8))} for i in range(size)
    ]
    cases = []
    if not args.large_sheet:
        cases.extend(
            [
                ("/health", {"status": "ok"}, 1000),
                (
                    "/v1/game/translate?ver=bench&key=" + ",".join(KEYS),
                    dict.fromkeys(KEYS, "test"),
                    100,
                ),
            ]
        )
    cases.append(
        ("/v1/game/query?ver=bench&sheet=items", rows, 5 if args.large_sheet else 100)
    )
    with tempfile.TemporaryDirectory() as directory:
        db_port = port()
        with (
            child(
                [
                    "mongod",
                    "--bind_ip",
                    HOST,
                    "--port",
                    str(db_port),
                    "--dbpath",
                    directory,
                ]
            ) as mongo,
            MongoClient(HOST, db_port, serverSelectionTimeoutMS=15000) as client,
        ):
            status = client.admin.command("serverStatus")
            if status["pid"] != mongo.pid:
                raise RuntimeError("unexpected database process")
            print("MongoDB", status["version"])
            if args.combat_lab:
                fixture = {
                    "pairing": combat_lab.pairing,
                    "rankings": combat_lab.rankings,
                }
                cases = [fixture[args.combat_lab](client.bench)]
            else:
                seed(client.bench, rows)
            run(args.binary, client, db_port, cases)

"""Synthetic API upload smoke test on loopback, with mongod on PATH and pymongo 4.

Run from a clean checkout after cargo build --locked -p rokbattles-api:
    python3 crates/apps/rokbattles-api/benches/uploads.py target/debug/rokbattles-api
"""

import gzip
import hashlib
import http.client
import json
import secrets
import socket
import sys
import tempfile
import time
from pathlib import Path

from pymongo import MongoClient

from loopback import HOST, child, port

# Persistent.Mail.42, type Battle, receiver player_1, timestamp 42.
DIRECT = bytes.fromhex(
    "ffe68f68fd3f3b2e1f050402000000696404020000003432040400000074797065"
    "0406000000426174746c65040800000072656365697665720408000000706c6179"
    "65725f31040700000070616464696e670400000000040400000074696d65034045"
    "000000000000ff"
)
# Synthetic Battle2 MailEntity with a zlib-compressed {"Attacks":{},"Id":123}.
ENTRY = bytes.fromhex(
    "0a03313233120673797374656d1a0673797374656d2208706c617965725f314a07"
    "426174746c6532420741726368697665502a321f789cab56722c29494cce2e56b2"
    "aaaed551f24c51b2323432ae05005bed0727900101880117"
)


def message(name, fields):
    return {
        "name": name,
        "fields": [
            {"number": n, "name": key, "type": int(kind), "label": 1}
            for n, (key, kind) in enumerate((f.split(":") for f in fields.split()), 1)
        ],
    }


def descriptor(path):
    entity = message(
        "MailEntity",
        "MailId:9 Sender:9 SenderInfo:9 Receiver:9 Title:9 Body:12 Status:14 Box:9 "
        "Type:9 Timestamp:3 ReceiverInfo:9 Scene:14 ServerId:5 Attachments:11 "
        "PrevBox:9 Addtion:12 OriLen:5 Tag:5 FlagList:9 SenderTradeTime:3 HoldTag:5 "
        "ReportMerge:5 PreMailId:9 StarLevel:5 AttacksBody:11",
    )
    messages = [entity, message("MailReportAttack", "Attack:9 Body:12")]
    path.write_text(json.dumps({"schema_version": 2, "descriptors": {"messages": messages}}))


def part(data, direct=False):
    headers = '--test\r\nContent-Disposition: form-data; name="mail"'
    if direct:
        headers += '; filename="Persistent.Mail.42"\r\nContent-Encoding: gzip'
        data = gzip.compress(data)
    return (headers + "\r\nContent-Type: application/octet-stream\r\n\r\n").encode() + data + b"\r\n"


def exercise(api_port, env, mails):
    def post(payload, expected, relay=False, trusted=True):
        headers = {
            "Content-Type": "multipart/form-data; boundary=test",
            "User-Agent": "ROKBattles/1.0",
            "CF-Connecting-IP": "192.0.2.1",
        }
        if trusted:
            headers["X-Upload-Origin"] = env["UPLOAD_ORIGIN_TOKEN"]
        if relay:
            headers["Authorization"] = "Bearer " + env["RELAY_TOKEN"]
        path = "/v2/relay/upload" if relay else "/v2/upload"
        conn = http.client.HTTPConnection(HOST, api_port, timeout=30)
        try:
            conn.request("POST", path, payload + b"--test--\r\n", headers)
            response = conn.getresponse()
            assert response.status == expected, (response.status, expected)
            body = response.read()
            return json.loads(body) if body else None
        finally:
            conn.close()

    file = part(DIRECT, direct=True)
    post(file, 403, trusted=False)
    post(part(b"{}", direct=True), 400)
    for code, outcome in [(201, "stored"), (200, "skipped")]:
        assert post(file, code) == {"mail_id": "42", "mail_type": "Battle", "status": outcome}
    assert mails.find_one({"mail.id": "42"})["metadata"]["checksum"] == hashlib.sha256(DIRECT).hexdigest()
    context = b'--test\r\nContent-Disposition: form-data; name="server_id"\r\n\r\n1804\r\n'
    batch = context + part(ENTRY) + part(b"invalid") + part(ENTRY)
    results = post(batch, 200, relay=True)["results"]
    assert [(r["index"], r["status"]) for r in results] == [
        (0, "stored"), (1, "rejected"), (2, "skipped")
    ]
    assert mails.count_documents({}) == 2
    assert mails.index_information()["mail.id_1"]["unique"]


def run(binary, directory, db_port, client):
    artifact = Path(directory) / "descriptor.json"
    descriptor(artifact)
    api_port = port()
    env = {
        "MONGODB_URI": f"mongodb://{HOST}:{db_port}/upload_test",
        "BIND_ADDR": f"{HOST}:{api_port}",
        "RATE_LIMIT_MODE": "cloudflare",
        "DISCORD_CLIENT_ID": "fixture",
        "DISCORD_CLIENT_SECRET": "fixture",
        "DISCORD_REDIRECT_URI": "http://localhost/callback",
        "UPLOAD_ARTIFACT_PATH": str(artifact),
        "UPLOAD_ORIGIN_TOKEN": secrets.token_hex(32),
        "RELAY_TOKEN": secrets.token_hex(32),
    }
    with child([binary], env=env) as api:
        for _ in range(1800):
            if api.poll() is not None:
                raise RuntimeError("API exited before readiness")
            try:
                socket.create_connection((HOST, api_port), timeout=1).close()
                break
            except ConnectionRefusedError:
                time.sleep(0.05)
        else:
            raise TimeoutError("API did not start")
        exercise(api_port, env, client.upload_test.g_rok_mails)
        print("Direct and relay uploads passed")


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 2 or (Path(__file__).resolve().parents[1] / ".env").exists():
        sys.exit("Use Python assertions, a clean checkout without API .env and one API binary")
    db_port = port()
    with (
        tempfile.TemporaryDirectory() as directory,
        child(["mongod", "--bind_ip", HOST, "--port", str(db_port), "--dbpath", directory]) as mongo,
        MongoClient(HOST, db_port, serverSelectionTimeoutMS=15000) as client,
    ):
        if client.admin.command("serverStatus")["pid"] != mongo.pid:
            raise RuntimeError("unexpected database process")
        run(sys.argv[1], directory, db_port, client)

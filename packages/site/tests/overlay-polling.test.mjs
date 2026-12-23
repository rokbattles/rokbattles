import assert from "node:assert/strict";
import { test } from "node:test";
import { setImmediate } from "node:timers/promises";
import { startOverlayPolling } from "../src/components/(app)/overlay/overlay-polling.ts";

function fixture(t, replies) {
  const pending = new Map();
  const seen = [];
  const requests = [];
  let nextTimer = 0;

  t.mock.method(globalThis, "setTimeout", (callback, delay) => {
    pending.set(++nextTimer, { callback, delay });
    return nextTimer;
  });
  t.mock.method(globalThis, "clearTimeout", (timer) => pending.delete(timer));
  t.mock.method(globalThis, "fetch", async (url, { signal }) => {
    requests.push({ url, signal });
    assert.ok(replies.length, "unexpected poll");
    return replies.shift();
  });

  const stop = startOverlayPolling("fixture-token", {
    onFeed: (feed) => seen.push(feed),
    onUnavailable: () => seen.push("unavailable"),
    onReconnect: () => seen.push("reconnecting"),
  });
  t.after(stop);

  async function advance(expectedDelay) {
    await setImmediate();
    assert.equal(pending.size, 1);
    const [[timer, entry]] = [...pending];
    assert.equal(entry.delay, expectedDelay);
    pending.delete(timer);
    entry.callback();
    await setImmediate();
  }

  return { advance, pending, requests, seen, stop };
}

function throttled(header) {
  return new Response(null, {
    status: 429,
    headers: header == null ? undefined : { "Retry-After": header },
  });
}

test("429 honors seconds and HTTP-date without replacing feed, and recovers normal cadence", async (t) => {
  const now = Date.parse("2026-12-21T22:00:00Z");
  t.mock.method(Date, "now", () => now);
  const initial = { items: [{ id: "still-visible" }] };
  const recovered = { items: [{ id: "recovered" }] };
  const { advance, pending, requests, seen, stop } = fixture(t, [
    Response.json(initial),
    throttled("8"),
    throttled(new Date(now + 17_000).toUTCString()),
    Response.json(recovered),
  ]);

  await advance(3000);
  assert.deepEqual(seen, [initial, "reconnecting"]);
  await advance(8000);
  assert.deepEqual(seen, [initial, "reconnecting", "reconnecting"]);
  await advance(17_000);
  assert.deepEqual(seen, [initial, "reconnecting", "reconnecting", recovered]);
  assert.deepEqual(
    [...pending.values()].map(({ delay }) => delay),
    [3000]
  );
  assert.equal(requests.length, 4);
  assert.ok(requests.every(({ url }) => url === "/proxy/v1/overlay/fixture-token"));
  stop();
  assert.equal(pending.size, 0);
});

test("missing and malformed values back off, oversized hints are capped, and 404 stops", async (t) => {
  const { advance, pending, seen } = fixture(t, [
    throttled(null),
    throttled("1.5"),
    throttled("9999"),
    new Response(null, { status: 404 }),
  ]);

  await advance(6000);
  await advance(12_000);
  await advance(300_000);
  assert.deepEqual(seen, ["reconnecting", "reconnecting", "reconnecting", "unavailable"]);
  assert.equal(pending.size, 0);
});

test("stopping an in-flight poll aborts it and suppresses later feed updates", async (t) => {
  let resolve;
  const reply = new Promise((done) => {
    resolve = done;
  });
  const { pending, requests, seen, stop } = fixture(t, [reply]);
  await setImmediate();
  assert.equal(requests.length, 1);
  assert.equal(pending.size, 0);
  stop();
  assert.equal(requests[0].signal.aborted, true);
  resolve(Response.json({ items: [] }));
  await setImmediate();
  assert.deepEqual(seen, []);
  assert.equal(pending.size, 0);
});

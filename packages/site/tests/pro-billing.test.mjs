import assert from "node:assert/strict";
import { test } from "node:test";
import { billingSession, billingStatus } from "../src/lib/(app)/billing.ts";

test("only sends the selected action and accepts its hosted origin", async (t) => {
  const calls = [];
  let destination;
  t.mock.method(globalThis, "fetch", async (url, init) => {
    calls.push({ url, init });
    return Response.json({ url: destination });
  });
  for (const action of ["annual", "monthly", "portal"]) {
    destination =
      action === "portal"
        ? "https://billing.stripe.com/p/session/fixture"
        : "https://checkout.stripe.com/c/pay/fixture";
    assert.equal(await billingSession(action), destination);
    const { url, init } = calls.at(-1);
    assert.equal(url, "/proxy/v1/billing/session");
    assert.equal(init.method, "POST");
    assert.equal(init.cache, "no-store");
    assert.equal(init.redirect, "error");
    assert.deepEqual(JSON.parse(init.body), { action });
  }
  for (destination of [
    "http://billing.stripe.com/",
    "https://billing.stripe.com.example.invalid/",
    "https://checkout.stripe.com/",
    "https://user@billing.stripe.com/",
  ]) {
    await assert.rejects(billingSession("portal"));
  }
});

test("billing status comes only from an uncached account response", async (t) => {
  const signal = new AbortController().signal;
  let payload = { state: "pending", portal: true, resume: null, pro: false };
  t.mock.method(globalThis, "fetch", async (path, init) => {
    assert.equal(path, "/proxy/v1/billing");
    assert.equal(init.cache, "no-store");
    return Response.json(payload);
  });
  assert.deepEqual(await billingStatus(signal), payload);
  payload = { state: "inactive", pro: "false" };
  await assert.rejects(billingStatus(signal));
});

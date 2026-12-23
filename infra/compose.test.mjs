import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { test } from "node:test";

test("local MongoDB publishes only on loopback and keeps the container port", () => {
  const config = execFileSync(
    "docker",
    ["compose", "-f", "docker-compose.yml", "config", "--format", "json"],
    {
      cwd: new URL("../", import.meta.url),
      encoding: "utf8",
      env: { ...process.env, RELAY_TOKEN: "fixture" },
    }
  );
  const { services } = JSON.parse(config);
  const ports = services.mongo.ports;
  assert.equal(ports.length, 1);
  assert.equal(ports[0].host_ip, "127.0.0.1");
  assert.equal(ports[0].published, "4446");
  assert.equal(ports[0].target, 27017);
});

import { cpSync, existsSync } from "node:fs";

// Match the standalone layout in infra/platform.Dockerfile.
const site = ".next/standalone/packages/site";
if (!existsSync(`${site}/server.js`)) {
  throw new Error("Build the site first (see Testing the Next.js site in README.md).");
}
for (const assets of ["public", ".next/static"]) {
  cpSync(assets, `${site}/${assets}`, { recursive: true });
}
await import("../../.next/standalone/packages/site/server.js");

# ROK Battles

> [!IMPORTANT]
> ROK Battles is a fan-made project and is not affiliated with Lilith Games. Rise of Kingdoms® is a registered trademark of Lilith Games.

## What is ROK Battles

ROK Battles is a community-driven platform for sharing, exploring, and analyzing battle reports and viewing trends in Rise of Kingdoms.

## Contributing

This project is currently in early development. We're excited to share our work with the community and welcome your feedback! While we're actively improving things, please note that:

- Some APIs may change as we refine our approach
- Documentation might be incomplete in places
- There may be rough edges we haven't smoothed out yet

We welcome contributions through GitHub issues and pull requests.

### Prerequisites

1. [Rust](https://rust-lang.org/tools/install/) 1.100.1 or later
2. [Node.js](https://nodejs.org/en/) 26.x or later
3. [pnpm](https://pnpm.io)
4. [MongoDB](https://www.mongodb.com/try/download/community)

### Testing the Next.js site

Run these commands from the repository root with Node.js 26 and the pinned pnpm.
The site tests use synthetic inputs and need no backend, database, account or secrets.

```sh
pnpm install --frozen-lockfile
pnpm -F @rokbattles/site test
# Run just one Node test file
pnpm -F @rokbattles/site exec node --test tests/account-reports-source.test.mjs
```

For browser tests, start in a clean checkout without local environment files. Install
Rust with rustup and run the following in a POSIX shell. The first build compiles
WASM and downloads the pinned legal documents and fonts.

```sh
pnpm -F @rokbattles/site exec playwright install --only-shell chromium
pnpm -F @rokbattles/site generate:wasm
pnpm -F @rokbattles/site sync:legal
pnpm -F @rokbattles/site generate:datasets
API_URL=http://127.0.0.1:1 pnpm -F @rokbattles/site build
pnpm -F @rokbattles/site test:e2e
# Run just the navigation case
pnpm -F @rokbattles/site test:e2e docs.spec.ts -g "return to the documentation overview"
```

On Linux, add `--with-deps` to the Chromium install if system libraries are missing.
Playwright starts and stops the standalone production server on `127.0.0.1:3100`.
Rebuild after site changes. Test-only edits can reuse the same build, as CI does.
Failure traces stay in `packages/site/test-results/`.

- Put pure logic in `packages/site/tests/*.test.mjs` using `node:test`. Import
  TypeScript modules by relative path with the `.ts` extension. Node strips types
  but does not resolve the site's `@/` alias or transform JSX.
- Put browser flows and async Server Component checks in
  `packages/site/tests/e2e/*.spec.ts`. Import `test` and `expect` from `./fixtures`.
  Use role locators and wait for the destination URL and visible UI. The fixture
  allows only local docs and static assets. Extend the allowed paths deliberately.
- For a browser API request, register a specific `page.route` before navigation
  and use `route.fulfill({ json: ... })` with synthetic data. Browser routes cannot
  intercept server-side fetches. For those, start a local stub and point `API_URL`
  at it during **both** build and server startup in `playwright.config.ts`.
  Next embeds rewrites at build time. The default test commands use an unused
  loopback port so a live API is never needed.

### Local mail services

The ingress image needs a local protocol descriptor at
`crates/apps/rokbattles-ingress/artifacts/artifacts.json`. Make it readable by the container user (UID 10001).
From the repository root, run this to generate a temporary relay token for local testing.

```sh
RELAY_TOKEN="$(openssl rand -hex 32)" docker compose up --build site-ingress site-processor
```

Only ingress requires a nonempty `RELAY_TOKEN`. To run the processor and its MongoDB
dependency alone, use `docker compose up --build site-processor`.

## License

Except where noted, ROK Battles LLC licenses the code in this revision under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [LICENSE](./LICENSE) for the full license text.

Versions previously released under the MIT License or Apache License, Version 2.0 remain available under those licenses. Third-party components retain their own licenses and required notices.

### Your contributions

Unless explicitly agreed otherwise in writing, any contribution intentionally submitted for inclusion in this repository is licensed under the GNU Affero General Public License, version 3 only, without any additional terms or conditions.

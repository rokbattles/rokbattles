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

### Local mail services

The ingress image needs a local protocol descriptor at
`crates/apps/rokbattles-ingress/artifacts/artifacts.json`. Make it readable by the container user (UID 10001).
From the repository root, run this to generate a temporary relay token for local testing.

```sh
RELAY_TOKEN="$(openssl rand -hex 32)" docker compose up --build site-ingress site-processor
```

Only ingress requires a nonempty `RELAY_TOKEN`. To run the processor and its MongoDB
dependency alone, use `docker compose up --build site-processor`.

### Compare site bundles locally

After preparing the site assets in each checkout (see [AGENTS.md](./AGENTS.md)),
run `pnpm -F @rokbattles/site build --analyze` in each. With Python 3.9+ and
Node installed, compare the two output directories from the repository root.

```sh
sh packages/site/scripts/compare-next-builds.sh ../base/packages/site/.next packages/site/.next > report.md
```

The report shows route additions and removals, analyzer changes of at least
1 KiB, and estimated initial JavaScript gzip changes of at least 1 KiB for
prerendered routes measured in both builds. An unchanged comparison succeeds
with an empty report and a message on stderr.

## License

Except where noted, ROK Battles LLC licenses the code in this revision under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [LICENSE](./LICENSE) for the full license text.

Versions previously released under the MIT License or Apache License, Version 2.0 remain available under those licenses. Third-party components retain their own licenses and required notices.

### Your contributions

Unless explicitly agreed otherwise in writing, any contribution intentionally submitted for inclusion in this repository is licensed under the GNU Affero General Public License, version 3 only, without any additional terms or conditions.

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

The local MongoDB service has no authentication configured. Host tools can connect
at `127.0.0.1:4446`. Containers use `mongo:27017` on the Compose network.
Run `node --test infra/compose.test.mjs` to verify the port mapping without starting services.

## License

Except where noted, ROK Battles LLC licenses the code in this revision under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). See [LICENSE](./LICENSE) for the full license text.

Versions previously released under the MIT License or Apache License, Version 2.0 remain available under those licenses. Third-party components retain their own licenses and required notices.

### Your contributions

Unless explicitly agreed otherwise in writing, any contribution intentionally submitted for inclusion in this repository is licensed under the GNU Affero General Public License, version 3 only, without any additional terms or conditions.

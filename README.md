# sim(cluster)states

An ATProto-based **NationStates**-like political simulation written in **Rust**, rooted in the real culture, memes, lexicons, and debates of the Bluesky **simcluster**.

## Features

- **ATProto PDS OAuth 2.0 (PAR + PKCE S256 + ES256 DPoP):** Sign in with any Bluesky handle, DID, or self-hosted PDS URL—no app passwords required.
  - Works out of the box locally using ATProto's `http://localhost` loopback OAuth profile (`127.0.0.1:3000/oauth/callback`).
  - Supports public HTTPS web deployments automatically by setting `PUBLIC_URL=https://your-domain.example` (serves `/oauth/client-metadata.json`).
- **Sovereign Nations on Your PDS:** Founding or editing your nation publishes a DAG-CBOR-compliant `net.simclusterstates.nation` (`rkey: "self"`) record directly to your Personal Data Server (with an optional checkbox to also announce your founding via `app.bsky.feed.post`).
- **Browse Nations & World Census:** Search and filter nations, sort by any of **86 statistical scales** (**50 official NationStates World Census scales** + **36 bespoke Simcluster / AI / Rationalist / ATProto indices**), inspect live `at://` records, or sync any ATProto handle's nation directly from their PDS.
- **300+ Simcluster-Themed NationStates Issues:** Each issue uses a NationStates-style macro & deterministic random naming engine (`@@NAME@@`, `@@DEMONYM@@`, `@@RANDOMNAME1@@`, `@@SIMHANDLE1@@`, `@@MODELNAME@@`, `@@AILAB@@`, `@@GROUPHOUSE@@`, `@@SUBSTACK@@`, `@@PDSHOST@@`, `@@FACTION@@`, plus specific simcluster cultural nods). Enacting policies updates your stats, classification, population, and happenings, writing both `net.simclusterstates.decision` and updated `net.simclusterstates.nation` records to your PDS.
- **Minimal NationStates-Inspired Aesthetic:** Fast, server-rendered Rust (`axum`) HTML with classic green banner, sidebar navigation, heraldic/simcluster SVG flag designer, Big Three freedom meters, and tabular Census rankings.

## Quick Start

```bash
cargo run
```

Then open **http://127.0.0.1:3000** in your browser.

> **Note for local PDS OAuth:** Visit `http://127.0.0.1:3000` (not `localhost:3000`) so your session cookie stays on the same origin as the ATProto loopback redirect URI (`http://127.0.0.1:3000/oauth/callback`).

### Configuration (Environment Variables)

| Variable | Default | Description |
| --- | --- | --- |
| `BIND_HOST` | `127.0.0.1` | TCP address to bind |
| `PORT` | `3000` | Port to listen on |
| `DB_PATH` | `simclusterstates.db` | SQLite database path |
| `DATA_DIR` | `data` | Directory containing `stats.json`, `names.json`, and `issues/` |
| `PUBLIC_URL` | *(unset — loopback mode)* | Public HTTPS origin for production web OAuth client metadata |
| `SEED_DEMO` | `1` | Set to `0` to disable seeding the 6 sample nations on an empty DB |

## ATProto Lexicons

- [`lexicons/net/simclusterstates/nation.json`](lexicons/net/simclusterstates/nation.json) (`net.simclusterstates.nation`, `rkey: "self"`)
- [`lexicons/net/simclusterstates/decision.json`](lexicons/net/simclusterstates/decision.json) (`net.simclusterstates.decision`, `key: "tid"`)

All numeric stat values are stored as integers (`0..=1000`, representing `0.0` to `100.0`) to guarantee strict ATProto DAG-CBOR compatibility on every PDS.

## Simcluster Cultural Study & Data

- [`docs/simcluster-cultural-report.md`](docs/simcluster-cultural-report.md) — Primary-source ethnographic report conducted via ATProto record analysis of the Bluesky simcluster.
- [`data/stats.json`](data/stats.json) — 86 stats (50 official NationStates World Census scales + 36 bespoke Simcluster scales).
- [`data/names.json`](data/names.json) — NationStates + Simcluster randomized & specific naming pools.
- [`data/issues/`](data/issues/) — 320+ hand-crafted satirical policy issues across 10 thematic batches.

## Testing

```bash
cargo test
```

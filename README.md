# sim(cluster)states

An ATProto-based **NationStates**-like political simulation written in **Rust**, rooted in the real culture, memes, lexicons, and debates of the Bluesky **simcluster**.

## Features

- **ATProto PDS OAuth 2.0 (Confidential `private_key_jwt` + PAR + PKCE S256 + ES256 DPoP):** Sign in with any Bluesky handle, DID, or self-hosted PDS URL—no app passwords required.
  - Works out of the box locally using ATProto's `http://localhost` loopback OAuth profile (`127.0.0.1:3000/oauth/callback`).
  - Supports public HTTPS web deployments (including subpath mounts like `PUBLIC_URL=https://eriskii.net/simclusterstates`) as a full **Confidential ATProto OAuth client**: auto-generates and persists an ES256 signing keypair with RFC 7638 JWK thumbprint `kid`, serves `/oauth/client-metadata.json` and `/oauth/jwks.json`, signs unique-`jti` RFC 7523 `client_assertion` JWTs on PAR/token/refresh requests, serializes single-use refresh tokens per session, enforces SSRF/DNS endpoint validation, CSRF origin checks, and `HttpOnly; Secure; SameSite=Lax` cookies.
- **Sovereign Nations on Your PDS:** Founding or editing your nation publishes a DAG-CBOR-compliant `net.simclusterstates.nation` (`rkey: "self"`) record directly to your Personal Data Server (including all 86 integer stats, active national policies, flag, classification, and recent headlines, with an optional checkbox to also announce your founding via `app.bsky.feed.post`).
- **NationStates-Faithful Minimal UI & 86 Bespoke Stat Icons:** Illustrated dynamic nation hero banners, classic NationStates sub-tabs (`Overview`, `People`, `Government`, `Economy`, `Simcluster`, `Policies`, `4D Mobius`, `Rankings`, `PDS Record`), custom 16×16 SVG icons for all 86 stats (**50 official NationStates World Census scales** + **36 bespoke Simcluster indices**), and World Census leaderboards.
- **150 Bidirectional National Policies (75 Opposing Pairs):** **110 regular NationStates policies (55 pairs)** across governance, economy, labor, banking, antitrust, policing, prisons, courts, environment, health, defense, education, media, housing, and everyday civic life, plus **40 Simcluster/ATProto policies (20 pairs)**, persisted directly on your PDS.
- **Minor Mobius's 4D Classification & Dimensionality Lab (`/dimensions`):** Interactive rotating ℝ⁴ Tesseract projection (`Civil Rights × Economy × Political Freedom × Simcluster W-Axis`) with 4D Hot-Ribbon Flow, Hollow-Sphere Eyelets, Kikibouba 6-Axis Radar, ℝ⁸⁶ → ℝ² World Manifold scatterplot, nearest-neighbor/antipodal-nemesis ℝ⁸⁶ distance geometry, and "At Least As Real As Santa" scores.
- **700 Issues on a Server-Backed 2-Hour Cadence:** **350 Classic NationStates-style issues** + **350 Simcluster issues** (including Minor Mobius 4D dimensionality & `@basin.zone` cameos), arriving automatically at **1 issue every 2 hours** (max 5 queued, configurable via `ISSUE_INTERVAL_SECS`) with deterministic SplitMix64 random + specific naming macros. All 700 issues can also be previewed anytime in `/codex`.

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
| `PUBLIC_URL` | *(unset — loopback mode)* | Public HTTPS URL (supports subpaths, e.g. `https://eriskii.net/simclusterstates`) for confidential web OAuth |
| `OAUTH_CLIENT_JWK` | *(auto-persisted in SQLite)* | Optional explicit ES256 private JWK JSON for `private_key_jwt` client authentication |
| `ISSUE_INTERVAL_SECS` | `7200` (2 hours) | Seconds between automatic issue arrivals |
| `MAX_QUEUED_ISSUES` | `5` | Maximum active issues queued on a nation's desk |
| `ALLOW_INSTANT_DRAW` | `0` | Set to `1` to enable a dev button to draw issues immediately |
| `SEED_DEMO` | `1` | Set to `0` to disable seeding the 7 sample nations on an empty DB |

## ATProto Lexicons

- [`lexicons/net/simclusterstates/nation.json`](lexicons/net/simclusterstates/nation.json) (`net.simclusterstates.nation`, `rkey: "self"`)
- [`lexicons/net/simclusterstates/decision.json`](lexicons/net/simclusterstates/decision.json) (`net.simclusterstates.decision`, `key: "tid"`)

All numeric stat values are stored as integers (`0..=1000`, representing `0.0` to `100.0`) to guarantee strict ATProto DAG-CBOR compatibility on every PDS.

## Simcluster Cultural Study & Data

- [`docs/simcluster-cultural-report.md`](docs/simcluster-cultural-report.md) — Primary-source ethnographic report conducted via ATProto record analysis of the Bluesky simcluster.
- [`data/stats.json`](data/stats.json) — 86 stats (50 official NationStates World Census scales + 36 bespoke Simcluster scales).
- [`data/names.json`](data/names.json) — NationStates + Simcluster randomized & specific naming pools.
- [`data/policies.json`](data/policies.json) — 150 bidirectional national policies (75 opposing pairs: 110 classic NationStates + 40 Simcluster).
- [`data/issues/`](data/issues/) — 700 hand-crafted satirical policy issues across 22 thematic batches (350 Classic NationStates + 350 Simcluster).

## Testing

```bash
cargo test
```

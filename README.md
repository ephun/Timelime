# Timelime

A timeline-first index for self-hosted life data.

Timelime caches only condensed, searchable metadata. The original photo, trip, message, listen, or document remains in the app that handles it best. Selecting an event opens that app's canonical URL.

## v1

- One compact, dark timeline with mouse, touch, and keyboard pan/zoom
- Density-aware LOD buckets for wide ranges and millions of cached points
- SQLite WAL store with indexed integer timestamps
- First-run owner setup, Argon2id passwords, opaque sessions, and hashed API keys
- Idempotent event cache keyed by `(source, external_id)`
- Cross-app entity consolidation through normalized `kind:value` keys
- External deep links only; no duplicate media or rich-content viewer
- Single Rust binary with embedded UI assets

## Why Rust, not Rattle yet

Rattle was preferred, but its own research-preview documentation says it is not maintained, is not security audited, has known holes, and should not be used for deployment with untrusted input. Authentication and third-party API ingestion are security boundaries, so v1 uses Rust. The storage and API seams are intentionally small enough to move verified pure logic to Rattle when its ecosystem is suitable for a self-hosted service.

## Run

Requirements: Rust 1.85 or newer.

```sh
cargo run --release
```

Open `http://127.0.0.1:6180`. On first use, create the owner account.

Configuration:

| Variable | Default |
| --- | --- |
| `TIMELIME_ADDRESS` | `127.0.0.1:6180` |
| `TIMELIME_DATABASE` | `timelime.db` |
| `RUST_LOG` | `timelime=info,tower_http=info` |

## Connect an app

Create an API key with the key icon. A bridge or webhook then sends condensed metadata:

```sh
curl -X POST http://127.0.0.1:6180/api/v1/events \
  -H 'Authorization: Bearer tlm_…' \
  -H 'Content-Type: application/json' \
  -d '{
    "external_id": "01H…",
    "source": "immich",
    "kind": "photo",
    "title": "Lake",
    "start_ms": 1735689600000,
    "end_ms": null,
    "url": "https://immich.example/photos/01H…",
    "color": "#8b5cf6",
    "entities": ["person:Ethan", "place:Lake Louise"]
  }'
```

Sending the same `source` and `external_id` updates the cache entry. Timelime stores no photo, coordinates, message body, or playback payload unless a bridge deliberately puts it in the short title.

Good bridge targets include Dawarich, Immich, Msgvault, Multi-Scrobbler, Koito, Maloja, and GrafanaMusicVis. A bridge owns source-specific pagination and maps each item to the stable event envelope above.

### Built-in Immich connector

Timelime can pull condensed asset metadata directly from Immich without copying media. Set `TIMELIME_IMMICH_URL`, `TIMELIME_IMMICH_PUBLIC_URL`, and `TIMELIME_IMMICH_API_KEY_FILE`; optionally set `TIMELIME_IMMICH_SYNC_SECONDS` (minimum 30, default 300). The API key needs `asset.read` and `asset.view`. The timeline proxies authenticated thumbnails on demand and each event opens Immich's `/photos/{asset-id}` view.

### Built-in Dawarich connector

Set `TIMELIME_DAWARICH_URL`, `TIMELIME_DAWARICH_PUBLIC_URL`, and `TIMELIME_DAWARICH_API_KEY_FILE`; optionally set `TIMELIME_DAWARICH_SYNC_SECONDS`. Timelime indexes Dawarich visits as real start/end spans, including suggested and confirmed visits while excluding declined visits. Place, city, and country become cross-app entity keys and clicks open the visit in Dawarich.

## Bounds and calendar views

The visible range is clamped from April 18, 2003 at 1:47 PM America/Denver through the current instant. The toolbar provides dedicated day and week calendar views; pan, zoom, keyboard navigation, and Today all honor those bounds.

### Built-in msgvault connector

Set `TIMELIME_MSGVAULT_URL`, `TIMELIME_MSGVAULT_PUBLIC_URL`, and `TIMELIME_MSGVAULT_API_KEY_FILE`; optionally set `TIMELIME_MSGVAULT_SYNC_SECONDS`. Timelime consumes msgvault's cursor-based message change feed, persists the opaque cursor, and indexes condensed message metadata without copying bodies or attachments. Clicks open the source message in msgvault.

### Modular connections

The authenticated Connections page configures and tests Immich, Dawarich, MsgVault, Yamtrack-style media servers such as Cinetrack, and Koito-style listening servers such as GrafanaMusicVis. Credentials are written to mode-600 files and are never returned by the settings API. Enabled connectors read current settings on every polling cycle, so saved changes apply without replacing the container.

### Cache boundary

Connected apps remain authoritative. Timelime never copies media, message bodies, location payloads, artwork, or source-specific records. Its `events` table is a rebuildable condensed index containing only the fields needed to render and consolidate the timeline: source reference, type, title, time bounds, deep link, color, and entity keys. Connectors read source APIs; cached index rows may be refreshed or discarded and rebuilt without affecting source services.

### Built-in Cinetrack and GrafanaMusicVis connectors

Cinetrack history becomes watch events linked to the source detail page. GrafanaMusicVis history becomes listen events linked to the music app, with artist and album entity keys. Both connectors remain read-only toward their source services.

## Timeline API

Authenticated browser sessions read:

`GET /api/timeline?from_ms=<unix-ms>&to_ms=<unix-ms>&pixels=<viewport-width>`

At low density the response contains events. At high density it contains time buckets with counts. Bucket width is selected from the requested time span and viewport width; the browser never receives every point for an overview.

## Data model

- `events`: condensed metadata and canonical external URL
- `entities`: normalized cross-app identities such as `person:ethan`
- `event_entities`: many-to-many consolidation links
- `api_keys`: SHA-256 digests only; plaintext is shown once
- `sessions`: hashed opaque tokens with expiry

SQLite is deliberate for v1 appdata portability. Timestamp and source/time indexes keep range scans bounded, while SQL aggregation supplies LOD. The store API is isolated so a TimescaleDB adapter can be added without changing bridges or the timeline client.

## Test

```sh
cargo test
cargo clippy --all-targets --all-features -- -D warnings
```

## License

AGPL-3.0-or-later.

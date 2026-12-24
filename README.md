# ruststream-plugins

RustStream WASM (`.wasm`) and Tier-1 declarative (`.provider.json`) plugins ported from the [Phisher CloudStream repository](https://github.com/phisher98/cloudstream-extensions-phisher).

## Add to RustStream

Paste the repository manifest URL into RustStream:

```text
https://raw.githubusercontent.com/Sartuck/ruststream-plugins/main/repo.json
```

## Contents

- `repo.json` — Repository manifest pointing to `plugins.json`.
- `plugins.json` — Plugin catalog (84 entries) with SHA-256 digests and `permissions.allowedDomains` (the lists are empty, meaning unrestricted HTTPS).
- `dist/` — Compiled `wasm32-unknown-unknown` release `.wasm` binaries (87 plugins).
- `declarative/` — Tier-1 declarative `.provider.json` providers (`GoldenAudiobooks.provider.json`).
- `wasm/` — Cargo workspace containing `phisher_common` and 87 plugin crates under `wasm/crates/`.

### App version

These builds need a RustStream version with torrents and the sub/dub picker. Older versions list dubbed anime episodes twice and cannot play `YTS`, `TorraStream` or the torrents of `StremioAddon`.

Title pages look up ids, cast, ratings and episode details by title on AniList (anime) and Cinemeta (everything else).

### Skipped / Upstream Notes

- **Skipped (non-`MainAPI` extensions)**: `Ultima` (homepage aggregator / Firebase sync), `WatchParty` (Watch-Together UI extension).
- **Upstream constraints**:
  - `AniVortex`: Upstream API signs requests with `SHA256withECDSA` device-registered keys not exposed by `ruststream_sdk::host`.
  - `Gotaku`: `?k=10` sealed endpoints use APK-specific AES-GCM + zlib sealing.
- **Built but kept out of the catalog**:
  - `TamilMV`: Its site address no longer resolves.
  - `MovieBoxProvider`: The API answers 441 "miss token".
  - `Jellyfin`: Needs `http://localhost` (with server/token configuration in request data), but RustStream allows only HTTPS.
  - `Comix`: Comic reader with no video (`load_links` returns an empty list).

## Build & Test

The SDK is a path dependency, so clone https://github.com/Sartuck/ruststream next to this repo (sibling folder named `ruststream`).

Requires `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`):

```sh
cargo build --manifest-path wasm/Cargo.toml --workspace --target wasm32-unknown-unknown --release
```

Test any compiled plugin locally with `ruststream-cli`:

```sh
ruststream-cli plugin test dist/Topcartoons.wasm --query "tom"
ruststream-cli provider test declarative/GoldenAudiobooks.provider.json --query "harry potter"
```

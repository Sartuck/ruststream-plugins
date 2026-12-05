# ruststream-plugins

RustStream WASM (`.wasm`) and Tier-1 declarative (`.provider.json`) plugins ported from the [Phisher CloudStream repository](https://github.com/phisher98/cloudstream-extensions-phisher).

## Add to RustStream

Paste the repository manifest URL into RustStream:

```text
https://raw.githubusercontent.com/Sartuck/ruststream-plugins/main/repo.json
```

## Contents

- `repo.json` — Repository manifest pointing to `plugins.json`.
- `plugins.json` — Plugin catalog (91 entries) with SHA-256 digests and `permissions.allowedDomains`.
- `dist/` — Compiled `wasm32-unknown-unknown` release `.wasm` binaries (90 plugins).
- `declarative/` — Tier-1 declarative `.provider.json` providers (`GoldenAudiobooks.provider.json`).
- `wasm/` — Cargo workspace containing `phisher_common` and 90 plugin crates under `wasm/crates/`.

### Skipped / Upstream Notes

- **Skipped (non-`MainAPI` extensions)**: `Ultima` (homepage aggregator / Firebase sync), `WatchParty` (Watch-Together UI extension).
- **Upstream constraints**:
  - `AniVortex`: Upstream API signs requests with `SHA256withECDSA` device-registered keys not exposed by `ruststream_sdk::host`.
  - `Gotaku`: `?k=10` sealed endpoints use APK-specific AES-GCM + zlib sealing.
  - `Comix`: Comic/manga reader in CloudStream (`load_links` returns an empty list).
  - `Jellyfin`: Expects server/token configuration in request data.

## Build & Test

Requires `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`):

```sh
cargo build --manifest-path wasm/Cargo.toml --workspace --target wasm32-unknown-unknown --release
```

Test any compiled plugin locally with `ruststream-cli`:

```sh
ruststream-cli plugin test dist/Topcartoons.wasm --query "tom"
ruststream-cli provider test declarative/GoldenAudiobooks.provider.json --query "harry potter"
```

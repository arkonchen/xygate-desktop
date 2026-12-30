# xygate-desktop

Cross-platform Tauri v2 desktop client for macOS and Windows that logs in/registers against `https://xygate.xyz` (`new-api`), supports redemption code and web top-up, and installs/updates Codex while atomically configuring the relay URL and API key.

## Features

- System keychain session storage via `keyring` (`xyz.xygate.desktop`).
- Dynamic login/register UI driven by `GET /api/status` (`email_verification`, `turnstile_check`).
- Redemption code top-up (`POST /api/user/topup`) and browser web top-up link with focus auto-refresh.
- Manifest-driven download from `https://xygate.xyz/downloads/codex/latest/manifest.json` with HTTP `Range` resume, fallback URLs, and SHA-256 verification.
- macOS DMG install/update (`hdiutil` + `ditto`) and Windows MSIX / non-admin portable install with launcher.
- Idempotent atomic merge of `~/.codex/config.toml` and `~/.codex/auth.json` with one-time backup and restore.

## Environment overrides (development/testing)

- `XYGATE_BASE_URL`: Overrides `https://xygate.xyz`.
- `XYGATE_MANIFEST_URL`: Overrides `https://xygate.xyz/downloads/codex/latest/manifest.json`.

## Local commands

```bash
npm install
npm run typecheck
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

For interactive desktop development:

```bash
npm run tauri dev
```

#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

artifacts_dir="$tmp_dir/artifacts"
target_dir="$tmp_dir/www"
mkdir -p "$artifacts_dir" "$target_dir/desktop/0.0.1" "$target_dir/desktop/0.0.2"
touch -t 202612010000 "$target_dir/desktop/0.0.1"
touch -t 202612150000 "$target_dir/desktop/0.0.2"

printf 'mac-arm64' >"$artifacts_dir/xygate.Desktop_0.1.0_aarch64.dmg"
printf 'mac-x64' >"$artifacts_dir/xygate.Desktop_0.1.0_x64.dmg"
printf 'win-exe' >"$artifacts_dir/xygate.Desktop_0.1.0_x64-setup.exe"
printf 'win-msi' >"$artifacts_dir/xygate.Desktop_0.1.0_x64_en-US.msi"

DEPLOY_MODE=local \
ALIYUN_TARGET_DIR="$target_dir" \
DOWNLOAD_BASE_URL="https://xygate.xyz/download" \
KEEP_RELEASES=2 \
PUBLISHED_AT="2026-12-31T08:30:00Z" \
bash "$script_dir/deploy-desktop-release.sh" "v0.1.0" "$artifacts_dir" "$repo_root/website/index.html" "$repo_root/website/install.sh"

test -f "$target_dir/desktop/index.html"
test -f "$target_dir/desktop/latest/install.sh"
test -f "$target_dir/desktop/latest/manifest.json"
test -f "$target_dir/desktop/latest/SHA256SUMS.txt"
test -f "$target_dir/desktop/0.1.0/xygate.Desktop_0.1.0_aarch64.dmg"
test -d "$target_dir/desktop/0.0.2"
test ! -d "$target_dir/desktop/0.0.1"

python3 - "$target_dir/desktop/latest/manifest.json" <<'PY'
import json
import sys

m = json.load(open(sys.argv[1], "r", encoding="utf-8"))
assert m["version"] == "0.1.0"
assert set(m["artifacts"].keys()) == {
    "macos-arm64",
    "macos-x64",
    "windows-x64-exe",
    "windows-x64-msi",
}
PY

echo "PASS: test-deploy-desktop-release.sh"

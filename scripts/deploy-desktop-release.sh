#!/usr/bin/env bash
set -euo pipefail

version="${1:?Usage: deploy-desktop-release.sh <version> <artifacts_dir> <website_index_path> [website_install_sh]}"
artifacts_dir="${2:?Usage: deploy-desktop-release.sh <version> <artifacts_dir> <website_index_path> [website_install_sh]}"
website_index="${3:-website/index.html}"
website_install_sh="${4:-website/install.sh}"

deploy_mode="${DEPLOY_MODE:-ssh}"
target_dir="${ALIYUN_TARGET_DIR:-/opt/new-api/downloads}"
download_base_url="${DOWNLOAD_BASE_URL:-https://xygate.xyz/download}"
download_base_url="${download_base_url%/}"
keep_releases="${KEEP_RELEASES:-3}"
published_at="${PUBLISHED_AT:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}"

if [[ "$version" == v* ]]; then
  version="${version#v}"
fi
if ! [[ "$version" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]]; then
  echo "Invalid version string: $version" >&2
  exit 1
fi
if ! [[ "$keep_releases" =~ ^[0-9]+$ ]] || [[ "$keep_releases" -lt 1 ]]; then
  echo "KEEP_RELEASES must be a positive integer, got: $keep_releases" >&2
  exit 1
fi
if [[ ! -d "$artifacts_dir" ]]; then
  echo "Artifacts directory not found: $artifacts_dir" >&2
  exit 1
fi
if [[ ! -f "$website_index" ]]; then
  echo "Website index not found: $website_index" >&2
  exit 1
fi

stage_root="$(mktemp -d)"
trap 'rm -rf "$stage_root"' EXIT

python3 - "$version" "$artifacts_dir" "$stage_root" "$download_base_url" "$published_at" <<'PY'
import hashlib
import json
import os
import shutil
import sys
import urllib.parse

version, artifacts_dir, stage_root, base_url, published_at = sys.argv[1:]

patterns = [
    ("macos-arm64", lambda n: n.endswith("_aarch64.dmg")),
    ("macos-x64", lambda n: n.endswith("_x64.dmg")),
    ("windows-x64-exe", lambda n: n.endswith("_x64-setup.exe")),
    ("windows-x64-msi", lambda n: n.endswith("_x64_en-US.msi")),
]

all_files = []
for root, _, files in os.walk(artifacts_dir):
    for f in files:
        all_files.append(os.path.join(root, f))


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


version_dir = os.path.join(stage_root, "desktop", version)
latest_dir = os.path.join(stage_root, "desktop", "latest")
os.makedirs(version_dir, exist_ok=True)
os.makedirs(latest_dir, exist_ok=True)

artifacts = {}
checksum_lines = []
for key, matcher in patterns:
    matches = sorted(p for p in all_files if matcher(os.path.basename(p)))
    if not matches:
        continue
    src = matches[0]
    filename = os.path.basename(src)
    dst = os.path.join(version_dir, filename)
    shutil.copy2(src, dst)
    digest = sha256_file(dst)
    size = os.path.getsize(dst)
    url = f"{base_url}/desktop/{urllib.parse.quote(version)}/{urllib.parse.quote(filename)}"
    artifacts[key] = {
        "filename": filename,
        "url": url,
        "sha256": digest,
        "size": size,
    }
    checksum_lines.append(f"{digest}  {filename}")

if not artifacts:
    raise SystemExit(f"No matching desktop installers found under {artifacts_dir}")

checksums_text = "\n".join(checksum_lines) + "\n"
manifest_text = json.dumps(
    {
        "schemaVersion": 1,
        "app": "xygate-desktop",
        "version": version,
        "publishedAt": published_at,
        "artifacts": artifacts,
    },
    indent=2,
) + "\n"

for folder in (version_dir, latest_dir):
    with open(os.path.join(folder, "SHA256SUMS.txt"), "w", encoding="utf-8") as f:
        f.write(checksums_text)
    with open(os.path.join(folder, "manifest.json"), "w", encoding="utf-8") as f:
        f.write(manifest_text)

print(f"Staged xygate-desktop v{version} ({len(artifacts)} artifacts)")
PY

cp "$website_index" "$stage_root/desktop/index.html"
has_install_sh=0
if [[ -f "$website_install_sh" ]]; then
  cp "$website_install_sh" "$stage_root/desktop/latest/install.sh"
  chmod 755 "$stage_root/desktop/latest/install.sh"
  has_install_sh=1
fi

case "$deploy_mode" in
  local)
    desktop_root="${target_dir%/}/desktop"
    staging_dir="$desktop_root/.staging-${version}-$$"
    mkdir -p "$desktop_root/latest"
    rm -rf "$staging_dir"
    cp -R "$stage_root/desktop/$version" "$staging_dir"
    if [[ -d "$desktop_root/$version" ]]; then
      mv "$desktop_root/$version" "$desktop_root/.staging-old-${version}-$$"
      mv "$staging_dir" "$desktop_root/$version"
      rm -rf "$desktop_root/.staging-old-${version}-$$"
    else
      mv "$staging_dir" "$desktop_root/$version"
    fi

    cp "$stage_root/desktop/index.html" "$desktop_root/.index.html.tmp.$$"
    mv "$desktop_root/.index.html.tmp.$$" "$desktop_root/index.html"
    if [[ "$has_install_sh" -eq 1 ]]; then
      cp "$stage_root/desktop/latest/install.sh" "$desktop_root/latest/.install.sh.tmp.$$"
      mv "$desktop_root/latest/.install.sh.tmp.$$" "$desktop_root/latest/install.sh"
    fi
    cp "$stage_root/desktop/latest/SHA256SUMS.txt" "$desktop_root/latest/.SHA256SUMS.txt.tmp.$$"
    mv "$desktop_root/latest/.SHA256SUMS.txt.tmp.$$" "$desktop_root/latest/SHA256SUMS.txt"
    cp "$stage_root/desktop/latest/manifest.json" "$desktop_root/latest/.manifest.json.tmp.$$"
    mv "$desktop_root/latest/.manifest.json.tmp.$$" "$desktop_root/latest/manifest.json"

    python3 - "$desktop_root" "$version" "$keep_releases" <<'PY'
import os
import shutil
import sys

root, active, keep_raw = sys.argv[1:]
keep = int(keep_raw)
others = []
for name in os.listdir(root):
    if name == "latest" or name == active or name.startswith(".staging-"):
        continue
    full = os.path.join(root, name)
    if os.path.isdir(full):
        others.append((os.path.getmtime(full), full))
others.sort(reverse=True)
for _, full in others[max(0, keep - 1):]:
    print(f"Pruning old desktop release: {full}")
    shutil.rmtree(full)
PY
    echo "Local desktop deploy complete: $desktop_root/$version"
    ;;

  ssh)
    : "${ALIYUN_HOST:?ALIYUN_HOST is required for DEPLOY_MODE=ssh}"
    : "${ALIYUN_USER:?ALIYUN_USER is required for DEPLOY_MODE=ssh}"
    ssh_port="${ALIYUN_SSH_PORT:-22}"
    ssh_opts=(-p "$ssh_port" -o StrictHostKeyChecking=accept-new)
    if [[ -n "${ALIYUN_SSH_KEY_FILE:-}" ]]; then
      ssh_opts+=(-i "$ALIYUN_SSH_KEY_FILE")
    fi
    remote="${ALIYUN_USER}@${ALIYUN_HOST}"
    desktop_root="${target_dir%/}/desktop"
    staging_dir="$desktop_root/.staging-${version}-$(date +%s)"

    ssh "${ssh_opts[@]}" "$remote" "mkdir -p '$staging_dir' '$desktop_root/latest'"
    rsync -az --partial --checksum -e "ssh ${ssh_opts[*]}" "$stage_root/desktop/$version/" "${remote}:${staging_dir}/"

    ssh "${ssh_opts[@]}" "$remote" "bash -s -- '$desktop_root' '$version' '$staging_dir'" <<'EOF'
set -euo pipefail
desktop_root="$1"
version="$2"
staging_dir="$3"
old_dir="$desktop_root/.staging-old-${version}-$$"
if [[ -d "$desktop_root/$version" ]]; then
  mv "$desktop_root/$version" "$old_dir"
  mv "$staging_dir" "$desktop_root/$version"
  rm -rf "$old_dir"
else
  mv "$staging_dir" "$desktop_root/$version"
fi
EOF

    rsync -az -e "ssh ${ssh_opts[*]}" "$stage_root/desktop/index.html" "${remote}:${desktop_root}/.index.html.tmp"
    if [[ "$has_install_sh" -eq 1 ]]; then
      rsync -az -e "ssh ${ssh_opts[*]}" "$stage_root/desktop/latest/install.sh" "${remote}:${desktop_root}/latest/.install.sh.tmp"
      ssh "${ssh_opts[@]}" "$remote" "chmod 755 '${desktop_root}/latest/.install.sh.tmp' && mv '${desktop_root}/latest/.install.sh.tmp' '${desktop_root}/latest/install.sh'"
    fi
    rsync -az -e "ssh ${ssh_opts[*]}" "$stage_root/desktop/latest/SHA256SUMS.txt" "${remote}:${desktop_root}/latest/.SHA256SUMS.txt.tmp"
    rsync -az -e "ssh ${ssh_opts[*]}" "$stage_root/desktop/latest/manifest.json" "${remote}:${desktop_root}/latest/.manifest.json.tmp"
    ssh "${ssh_opts[@]}" "$remote" "mv '${desktop_root}/.index.html.tmp' '${desktop_root}/index.html' && mv '${desktop_root}/latest/.SHA256SUMS.txt.tmp' '${desktop_root}/latest/SHA256SUMS.txt' && mv '${desktop_root}/latest/.manifest.json.tmp' '${desktop_root}/latest/manifest.json'"

    ssh "${ssh_opts[@]}" "$remote" "bash -s -- '$desktop_root' '$version' '$keep_releases'" <<'EOF'
set -euo pipefail
desktop_root="$1"
active="$2"
keep="$3"
cd "$desktop_root"
mapfile -t versions < <(
  find . -maxdepth 1 -mindepth 1 -type d \
    ! -name latest \
    ! -name ".staging-*" \
    -printf "%T@ %f\n" | sort -rn | awk "{print \$2}"
)
kept=0
for dir in "${versions[@]}"; do
  if [[ "$dir" == "$active" ]]; then
    kept=$((kept + 1))
    continue
  fi
  if [[ "$kept" -lt "$keep" ]]; then
    kept=$((kept + 1))
    continue
  fi
  echo "Pruning old desktop release: $desktop_root/$dir"
  rm -rf -- "$desktop_root/$dir"
done
EOF
    echo "SSH desktop deploy complete: ${remote}:${desktop_root}/${version}"
    ;;

  *)
    echo "Unsupported DEPLOY_MODE: $deploy_mode (expected ssh or local)" >&2
    exit 1
    ;;
esac

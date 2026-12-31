#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This installer supports macOS only. Download Windows installers from https://xygate.xyz/" >&2
  exit 1
fi

manifest_url="${XYGATE_MANIFEST_URL:-https://xygate.xyz/download/desktop/latest/manifest.json}"
no_launch="${XYGATE_NO_LAUNCH:-0}"

arch="$(uname -m)"
if [[ "$arch" != "arm64" ]] && [[ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" == "1" ]]; then
  arch="arm64"
fi

case "$arch" in
  arm64)
    artifact_key="macos-arm64"
    ;;
  x86_64)
    artifact_key="macos-x64"
    ;;
  *)
    echo "Unsupported macOS architecture: $arch" >&2
    exit 1
    ;;
esac

tmp_dir="$(mktemp -d /tmp/xygate-install-XXXXXX)"
mount_dir="$tmp_dir/mnt"
mounted=0

cleanup() {
  if [[ "$mounted" -eq 1 && -d "$mount_dir" ]]; then
    hdiutil detach -force "$mount_dir" >/dev/null 2>&1 || true
  fi
  rm -rf "$tmp_dir"
}
trap cleanup EXIT

manifest_path="$tmp_dir/manifest.json"
echo "Fetching latest XYGate Desktop manifest ($artifact_key)..."
curl -fsSL "$manifest_url" -o "$manifest_path"

parsed_fields="$(osascript -l JavaScript - "$manifest_path" "$artifact_key" <<'JXA'
ObjC.import("Foundation");
function run(argv) {
  var path = argv[0];
  var key = argv[1];
  var data = $.NSData.dataWithContentsOfFile(path);
  if (!data) throw new Error("Failed to read manifest file");
  var str = $.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding).js;
  var manifest = JSON.parse(str);
  var item = manifest && manifest.artifacts && manifest.artifacts[key];
  if (!item || !item.url || !item.filename || !item.sha256) {
    throw new Error("Missing artifact entry for " + key);
  }
  return [manifest.version || "", item.filename, item.url, item.sha256, String(item.size || 0)].join("\t");
}
JXA
)"

IFS=$'\t' read -r version filename download_url expected_sha expected_size <<<"$parsed_fields"

if [[ -z "$download_url" || -z "$filename" || -z "$expected_sha" ]]; then
  echo "Failed to parse artifact metadata from manifest." >&2
  exit 1
fi
if [[ "$download_url" != https://* ]]; then
  echo "Refusing non-HTTPS download URL: $download_url" >&2
  exit 1
fi

dmg_path="$tmp_dir/$filename"
echo "Downloading XYGate Desktop v${version} (${filename})..."
curl -fL --progress-bar "$download_url" -o "$dmg_path"

echo "Verifying SHA-256 checksum..."
actual_sha="$(shasum -a 256 "$dmg_path" | awk '{print tolower($1)}')"
expected_sha_lower="$(printf '%s' "$expected_sha" | tr '[:upper:]' '[:lower:]')"
if [[ "$actual_sha" != "$expected_sha_lower" ]]; then
  echo "SHA-256 mismatch: expected $expected_sha_lower, got $actual_sha" >&2
  exit 1
fi

mkdir -p "$mount_dir"
echo "Mounting installer image..."
hdiutil attach -nobrowse -readonly -mountpoint "$mount_dir" "$dmg_path" >/dev/null
mounted=1

src_app="$(find "$mount_dir" -mindepth 1 -maxdepth 1 -name '*.app' | head -n 1)"
if [[ -z "$src_app" || ! -d "$src_app" ]]; then
  echo "No .app bundle found inside $filename" >&2
  exit 1
fi

app_name="$(basename "$src_app")"
target_root="/Applications"
if ! touch "$target_root/.xygate-write-test-$$" >/dev/null 2>&1; then
  target_root="$HOME/Applications"
  mkdir -p "$target_root"
else
  rm -f "$target_root/.xygate-write-test-$$"
fi

target_app="$target_root/$app_name"
staging_app="$target_root/.xygate-staging-$$.app"
old_app="$target_root/.xygate-old-$$.app"
rm -rf "$staging_app" "$old_app"

echo "Installing to $target_app..."
ditto "$src_app" "$staging_app"

if [[ -d "$target_app" ]]; then
  mv "$target_app" "$old_app"
  if ! mv "$staging_app" "$target_app"; then
    mv "$old_app" "$target_app"
    echo "Failed to swap in new app bundle." >&2
    exit 1
  fi
  rm -rf "$old_app"
else
  mv "$staging_app" "$target_app"
fi

hdiutil detach -force "$mount_dir" >/dev/null 2>&1 || true
mounted=0

echo "Installed XYGate Desktop v${version} to $target_app"
if [[ "$no_launch" != "1" ]]; then
  open -a "$target_app"
fi

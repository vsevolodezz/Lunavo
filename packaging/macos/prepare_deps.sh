#!/bin/bash
set -euo pipefail

arch="$1"
work="$2"
case "$arch" in
  arm64)
    artifact=15820771399
    digest=ee97fb4b6d80f127d0a06be12b1b7fdfbc8ab2075d3fed0653c7750887295674
    ;;
  x86_64)
    artifact=15820736343
    digest=42c0902a61e92e72b9f2b5ba99d32bb0a097e56633e71f09b2ce2fab6d6e74ea
    ;;
  *) echo "Unsupported architecture: $arch" >&2; exit 1 ;;
esac
revision=481d85063ad9dead4251fc199d3869acec6318c8
mkdir -p "$work"
work="$(cd "$work" && pwd)"
# Official IINA dependency recipe, not the IINA application or its UI.
git clone --quiet --filter=blob:none --no-checkout https://github.com/iina/deps-buildscripts.git "$work/recipe"
git -C "$work/recipe" checkout --quiet --detach "$revision"
test "$(git -C "$work/recipe" rev-parse HEAD)" = "$revision"

# The short-lived CI artifact is only an optimization. A permission failure,
# expiration or absent token uses the exact pinned source recipe instead.
archive="$work/upstream.zip"
if [[ -n "${GH_TOKEN:-}" ]] && curl --silent --show-error --fail --location --max-time 180 \
    -H "Authorization: Bearer $GH_TOKEN" -H "Accept: application/vnd.github+json" \
    "https://api.github.com/repos/iina/deps-buildscripts/actions/artifacts/$artifact/zip" \
    -o "$archive"; then
  printf '%s  %s\n' "$digest" "$archive" | shasum -a 256 -c -
  mkdir -p "$work/libs"
  unzip -q "$archive" -d "$work/libs"
  printf 'IINA upstream Actions run 47289327153, artifact %s, sha256 %s\n' "$artifact" "$digest" > "$work/provenance.txt"
else
  rm -f "$archive"
  echo "Exact upstream artifact unavailable; building pinned dependency sources."
  # Keep the read-only workflow token out of the third-party build process.
  unset GH_TOKEN GITHUB_TOKEN
  brew install nasm meson autoconf automake libtool cmake
  (cd "$work/recipe" && bash build.sh "$arch" && bash fix-install-names.sh "$arch")
  mkdir -p "$work/libs"
  cp "$work/recipe/output/$arch/"*.dylib "$work/libs/"
  printf 'Built from IINA dependency recipe commit %s\n' "$revision" > "$work/provenance.txt"
fi
find "$work/libs" -type f -name 'libmpv*.dylib' | grep -q .
printf '%s\n' "$revision" >> "$work/provenance.txt"

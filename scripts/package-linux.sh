#!/usr/bin/env bash
# Build Linux release packages (RPM + DEB) for MDOxide.
#
# Prerequisites:
#   cargo install cargo-deb cargo-generate-rpm
#
# Usage: ./scripts/package-linux.sh [--skip-build]
set -euo pipefail

cd "$(dirname "$0")/.."

for tool in cargo-deb cargo-generate-rpm; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "missing $tool (cargo install $tool)" >&2
        exit 1
    fi
done

if [[ "${1:-}" != "--skip-build" ]]; then
    echo "==> cargo build --release --locked (strip=symbols)"
    CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked
fi

BIN="target/release/mdoxide"
[[ -x "$BIN" ]] || { echo "missing $BIN" >&2; exit 1; }

VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)
[[ -n "$VERSION" ]] || { echo "could not read version from Cargo.toml" >&2; exit 1; }

# Build into clean output directories so stale packages cannot leak in.
rm -rf target/debian target/generate-rpm

echo "==> deb"
cargo deb --no-build --no-strip

echo "==> rpm"
cargo generate-rpm

shopt -s nullglob
deb_files=(target/debian/*.deb)
rpm_files=(target/generate-rpm/*.rpm)

if [[ ${#deb_files[@]} -ne 1 || ! -s "${deb_files[0]}" ]]; then
    echo "expected exactly one fresh .deb in target/debian" >&2
    exit 1
fi
if [[ ${#rpm_files[@]} -ne 1 || ! -s "${rpm_files[0]}" ]]; then
    echo "expected exactly one fresh .rpm in target/generate-rpm" >&2
    exit 1
fi
if [[ "${deb_files[0]}" != *"$VERSION"* || "${rpm_files[0]}" != *"$VERSION"* ]]; then
    echo "package version mismatch for $VERSION: ${deb_files[0]} ${rpm_files[0]}" >&2
    exit 1
fi

tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT
cp "${deb_files[0]}" "${rpm_files[0]}" "$tmpdir/"

mkdir -p dist
# Remove old packages of the same kinds so dist only contains this run's output.
rm -f dist/*.deb dist/*.rpm
cp "$tmpdir"/*.deb "$tmpdir"/*.rpm dist/

ls -lh dist/

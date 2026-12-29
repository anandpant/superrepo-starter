#!/bin/sh
set -eu

cd "$(dirname "$0")"
target_dir=${CARGO_TARGET_DIR:-../../target}
dist="$target_dir/dist"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' ../../apps/mallard-foundry/Cargo.toml)
[ -n "$version" ] || exit 1
package="mallard-foundry-$version"
case $(uname -s) in
  Darwin)
    ./install.sh --bundle-only
    mkdir -p "$dist"
    archive="$dist/$package-macos-$(uname -m).zip"
    ditto -c -k --keepParent "$target_dir/release/Mallard Foundry.app" "$archive"
    ;;
  Linux)
    cargo build --release --locked -p mallard-foundry
    work=$(mktemp -d)
    trap 'rm -r "$work"' EXIT
    mkdir -p "$dist" "$work/$package/icon"
    cp "$target_dir/release/mallard-foundry" install.sh ../../LICENSE ../../apps/mallard-foundry/NOTICE "$work/$package/"
    cp shell/icon/labs/README.md "$work/$package/ICON-CREDITS.md"
    cp shell/icon/icon-512.png shell/icon/icon.svg "$work/$package/icon/"
    archive="$dist/$package-linux-$(uname -m).tar.gz"
    tar -czf "$archive" -C "$work" "$package"
    ;;
  *) echo "Only macOS and Linux are supported." >&2; exit 1 ;;
esac
echo "Built $archive"

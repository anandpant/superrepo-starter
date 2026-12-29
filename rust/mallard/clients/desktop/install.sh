#!/bin/sh
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
app_name="Mallard Foundry"
bin_name="mallard-foundry"
target_dir=${CARGO_TARGET_DIR:-../../target}
case $target_dir in
  /*) ;;
  *) target_dir=$here/$target_dir ;;
esac
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

usage() {
  cat <<EOF
Usage: $0 [--prefix DIR] [--uninstall] [--bundle-only]

Builds and installs Mallard Foundry.

  macOS  Mallard Foundry.app in /Applications, or ~/Applications if
         /Applications isn't writable.
  Linux  Executable in ~/.local/bin, a desktop entry and icons under ~/.local/share.
         In a release package, it installs the binary that came with it.

  --prefix DIR   Install into DIR instead: the .app goes in DIR on macOS;
                 DIR replaces ~/.local on Linux.
  --uninstall    Remove what the install put there (same --prefix, if any).
  --bundle-only  macOS: build and assemble the app in mallard/target/release,
                 then stop.
EOF
}

die() {
  printf '%s\n' "$*" >&2
  exit 1
}

prefix=""
mode=install
while [ $# -gt 0 ]; do
  case $1 in
    --prefix)
      [ $# -ge 2 ] || die "--prefix needs a directory"
      prefix=$2
      shift 2
      ;;
    --prefix=*)
      prefix=${1#--prefix=}
      shift
      ;;
    --uninstall) mode=uninstall; shift ;;
    --bundle-only) mode=bundle; shift ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done
bundle="$target_dir/release/$app_name.app"
binary="$target_dir/release/$bin_name"
# A Linux release package ships the built binary next to this script.
prebuilt="$here/$bin_name"
art="$here/shell/icon"
license="$here/../../LICENSE"
notice="$here/../../apps/mallard-foundry/NOTICE"
icon_credits="$art/labs/README.md"
if [ -n "$prefix" ]; then
  mkdir -p "$prefix"
  prefix=$(CDPATH='' cd -- "$prefix" && pwd)
fi

os=$(uname -s)
case $os in
  Darwin | Linux) ;;
  *) die "Only macOS and Linux are supported." ;;
esac
[ "$mode" != bundle ] || [ "$os" = Darwin ] || die "--bundle-only is for macOS."

# Appends word $2 to the space-separated list named $1 unless it's already there.
add_word() {
  eval "case \" \$$1 \" in *\" $2 \"*) ;; *) $1=\"\${$1:+\$$1 }$2\" ;; esac"
}

check_cargo() {
  command -v cargo >/dev/null 2>&1 && return
  die "cargo isn't installed. Install Rust with rustup (https://rustup.rs):
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
then open a new shell and run this again."
}

check_linux_libraries() {
  missing="" apt="" dnf="" pacman=""
  have_pkg_config=1
  if ! command -v pkg-config >/dev/null 2>&1; then
    have_pkg_config=0
    add_word missing pkg-config
    add_word apt pkg-config
    add_word dnf pkgconf-pkg-config
    add_word pacman pkgconf
  fi
  for module in xcb xkbcommon xkbcommon-x11 wayland-client wayland-egl vulkan; do
    if [ "$have_pkg_config" = 1 ] && pkg-config --exists "$module"; then
      continue
    fi
    add_word missing "$module"
    case $module in
      xcb) a=libxcb1-dev d=libxcb-devel p=libxcb ;;
      xkbcommon) a=libxkbcommon-dev d=libxkbcommon-devel p=libxkbcommon ;;
      xkbcommon-x11) a=libxkbcommon-x11-dev d=libxkbcommon-x11-devel p=libxkbcommon-x11 ;;
      wayland-*) a=libwayland-dev d=wayland-devel p=wayland ;;
      vulkan) a=libvulkan-dev d=vulkan-loader-devel p=vulkan-icd-loader ;;
    esac
    add_word apt "$a"
    add_word dnf "$d"
    add_word pacman "$p"
  done
  [ -z "$missing" ] && return
  die "Missing build dependencies: $missing
Install them with one of:
  sudo apt install $apt
  sudo dnf install $dnf
  sudo pacman -S --needed $pacman
then run this again."
}

build() {
  echo "Building $app_name with cargo."
  (cd "$here" && cargo build --release --locked -p "$bin_name")
}

install_licenses() {
  mkdir -p "$1"
  install -m 644 "$license" "$notice" "$1/"
  install -m 644 "$icon_credits" "$1/ICON-CREDITS.md"
}

assemble_bundle() {
  rm -rf "$bundle"
  mkdir -p "$bundle/Contents/MacOS"
  install_licenses "$bundle/Contents/Resources"
  cp "$binary" "$bundle/Contents/MacOS/"
  plist="$bundle/Contents/Info.plist"
  cp "$here/macos/Info.plist" "$plist"
  version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/../../apps/mallard-foundry/Cargo.toml")
  [ -n "$version" ] || die "Mallard Foundry needs a version in Cargo.toml."
  plutil -insert CFBundleShortVersionString -string "$version" "$plist"
  plutil -insert CFBundleVersion -string "$version" "$plist"
  cp "$art/AppIcon.icns" "$bundle/Contents/Resources/"
  codesign --force --sign - "$bundle"
}

mac_apps_dir() {
  if [ -n "$prefix" ]; then
    echo "$prefix"
  elif [ -w /Applications ]; then
    echo /Applications
  else
    echo "$HOME/Applications"
  fi
}

install_mac() {
  dir=$(mac_apps_dir)
  dest="$dir/$app_name.app"
  mkdir -p "$dir"
  rm -rf "$dest"
  ditto "$bundle" "$dest"
  "$lsregister" -f "$dest"
  echo "Installed $dest. Open it from Spotlight, Launchpad or Finder."
}

uninstall_mac() {
  if [ -n "$prefix" ]; then
    set -- "$prefix/$app_name.app"
  else
    set -- "/Applications/$app_name.app" "$HOME/Applications/$app_name.app"
  fi
  removed=0
  for dest in "$@"; do
    [ -e "$dest" ] || continue
    "$lsregister" -u "$dest" || true
    rm -rf "$dest"
    echo "Removed $dest"
    removed=1
  done
  [ "$removed" = 1 ] || echo "$app_name.app isn't installed."
}

linux_paths() {
  root=${prefix:-$HOME/.local}
  bin="$root/bin/$bin_name"
  desktop="$root/share/applications/$bin_name.desktop"
  licenses="$root/share/licenses/$bin_name"
  icons="$root/share/icons/hicolor"
  png="$icons/512x512/apps/$bin_name.png"
  svg="$icons/scalable/apps/$bin_name.svg"
}

refresh_linux_caches() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$root/share/applications" || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$icons" || true
  fi
}

install_linux() {
  linux_paths
  mkdir -p "$(dirname "$bin")" "$(dirname "$desktop")" "$(dirname "$png")" "$(dirname "$svg")"
  install_licenses "$licenses"
  install -m 755 "$binary" "$bin"
  install -m 644 "$art/icon-512.png" "$png"
  install -m 644 "$art/icon.svg" "$svg"
  cat >"$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$app_name
Comment=Explore data with SQL and Bill
Exec=$bin
Icon=$bin_name
Terminal=false
Categories=Development;Database;
StartupWMClass=$bin_name
EOF
  chmod 644 "$desktop"
  refresh_linux_caches
  echo "Installed $bin and a launcher entry for $app_name."
  case ":$PATH:" in
    *":$(dirname "$bin"):"*) ;;
    *) echo "$(dirname "$bin") isn't on your PATH; add it to run $bin_name from a shell." ;;
  esac
}

uninstall_linux() {
  linux_paths
  for file in "$bin" "$desktop" "$png" "$svg" "$licenses/LICENSE" "$licenses/NOTICE" "$licenses/ICON-CREDITS.md"; do
    [ -e "$file" ] || continue
    rm -f "$file"
    echo "Removed $file"
  done
  rmdir "$licenses" 2>/dev/null || true
  refresh_linux_caches
}

case $mode in
  uninstall)
    if [ "$os" = Darwin ]; then uninstall_mac; else uninstall_linux; fi
    ;;
  bundle)
    check_cargo
    build
    assemble_bundle
    echo "Assembled $bundle"
    ;;
  install)
    if [ "$os" = Darwin ]; then
      check_cargo
      build
      assemble_bundle
      install_mac
    elif [ -f "$prebuilt" ]; then
      binary=$prebuilt
      art="$here/icon"
      license="$here/LICENSE"
      notice="$here/NOTICE"
      icon_credits="$here/ICON-CREDITS.md"
      install_linux
    else
      check_cargo
      check_linux_libraries
      build
      install_linux
    fi
    ;;
esac

#!/bin/sh
# Install the axe binary and its agent skill.
#
#   curl -fsSL https://axe-os.io/install.sh | sh
#
# Downloads the release tarball for this platform (Linux x86_64, macOS arm64),
# checks it against the release's SHA256SUMS, installs `axe` to ~/.local/bin
# and runs `axe skill install`. No sudo; shell rc files are left alone.
#
#   AXE_VERSION=vX.Y.Z    a specific release (default: the latest)
#   AXE_INSTALL_DIR=DIR   where `axe` goes (default: ~/.local/bin)
#   AXE_RELEASES_URL=URL  release download base (default: GitHub releases;
#                         scripts/test_install.sh points it at a fixture)
set -eu

repo=popodidi/axe
releases=${AXE_RELEASES_URL:-https://github.com/$repo/releases}
version=${AXE_VERSION:-}
install_dir=${AXE_INSTALL_DIR:-$HOME/.local/bin}

say() { printf 'axe: %s\n' "$*" >&2; }
die() { say "error: $*"; exit 1; }

command -v curl >/dev/null 2>&1 || die "curl is required"
fetch() { curl -fsSL --retry 2 -o "$2" "$1"; }

if [ -n "$version" ]; then
  case $version in v*) ;; *) version=v$version ;; esac
  sums_url=$releases/download/$version/SHA256SUMS
else
  sums_url=$releases/latest/download/SHA256SUMS
fi

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t axe-install)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

# The release's SHA256SUMS names every asset with its tag, so it also
# resolves the latest tag without the GitHub API.
fetch "$sums_url" "$tmp/SHA256SUMS" || die "could not download $sums_url"
tag=$(sed -n 's/.*[ *]axe-skills-\(v[^ ]*\)\.tar\.gz$/\1/p' "$tmp/SHA256SUMS" | head -n 1)
[ -n "$tag" ] || die "no release tag in $sums_url"

os=$(uname -s)
arch=$(uname -m)
# A Rosetta shell on Apple silicon reports x86_64.
if [ "$os" = Darwin ] && [ "$arch" = x86_64 ] \
  && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = 1 ]; then
  arch=arm64
fi
case $os/$arch in
  Linux/x86_64 | Linux/amd64) platform=linux-x86_64 ;;
  Darwin/arm64 | Darwin/aarch64) platform=macos-aarch64 ;;
  *)
    say "no release binary for $os $arch; install from source with Rust:"
    printf '\n  cargo install --locked --git https://github.com/%s --tag %s axe-os\n\n' "$repo" "$tag" >&2
    exit 1
    ;;
esac

asset=axe-$tag-$platform.tar.gz
expected=$(awk -v f="$asset" '$2 == f || $2 == "*" f { print $1; exit }' "$tmp/SHA256SUMS")
[ -n "$expected" ] || die "$asset is not in $sums_url"

say "downloading axe $tag ($platform)"
fetch "$releases/download/$tag/$asset" "$tmp/$asset" || die "could not download $asset"

if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$asset" | awk '{ print $1 }')
elif command -v shasum >/dev/null 2>&1; then
  actual=$(shasum -a 256 "$tmp/$asset" | awk '{ print $1 }')
else
  die "sha256sum or shasum is required to check the download"
fi
[ "$actual" = "$expected" ] || die "checksum mismatch for $asset (expected $expected, got $actual); nothing installed"

mkdir -p "$tmp/x"
tar -xzf "$tmp/$asset" -C "$tmp/x" axe || die "$asset has no axe binary"
mkdir -p "$install_dir"
# Replace through a rename so a running axe is not overwritten in place.
cp "$tmp/x/axe" "$install_dir/.axe.new"
chmod 755 "$install_dir/.axe.new"
mv -f "$install_dir/.axe.new" "$install_dir/axe"
say "installed $("$install_dir/axe" --version) to $install_dir/axe"

"$install_dir/axe" skill install

case ":$PATH:" in
  *":$install_dir:"*) ;;
  *) say "$install_dir is not on your PATH; add it in your shell profile: export PATH=\"$install_dir:\$PATH\"" ;;
esac

echo
echo "Done. Now ask your coding agent to \"Set up axe.\""
echo "Or step by step (about five minutes): the Quickstart at https://axe-os.io/docs"

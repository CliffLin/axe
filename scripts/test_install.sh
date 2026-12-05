#!/bin/sh
# Smoke test for install.sh against a local release fixture (no network):
# a tarball of the given axe binary plus SHA256SUMS, served as file:// URLs.
#
# Usage: scripts/test_install.sh <axe-binary>   (Linux x86_64)
set -eu

bin=${1:?usage: scripts/test_install.sh <axe-binary>}
root=$(cd "$(dirname "$0")/.." && pwd)
script=$root/install.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

tag=v9.9.9
rel=$work/releases
stage=$work/stage
mkdir -p "$rel/download/$tag" "$rel/latest/download" "$stage"
cp "$bin" "$stage/axe"
tar -czf "$rel/download/$tag/axe-$tag-linux-x86_64.tar.gz" -C "$stage" axe
printf 'skills\n' > "$rel/download/$tag/axe-skills-$tag.tar.gz"
(cd "$rel/download/$tag" && sha256sum axe-*.tar.gz > SHA256SUMS)
cp "$rel/download/$tag/SHA256SUMS" "$rel/latest/download/SHA256SUMS"

fail() { echo "FAIL: $*" >&2; exit 1; }

# run <home> <path> [VAR=value...]: install.sh under sh with a clean environment.
run() {
  home=$1 path=$2
  shift 2
  mkdir -p "$home"
  env -i HOME="$home" PATH="$path" AXE_RELEASES_URL="file://$rel" "$@" sh "$script" > "$work/out" 2>&1
}

base_path=/usr/local/bin:/usr/bin:/bin

# 1. The latest release into a scratch HOME's ~/.local/bin, with the skill.
h=$work/home1
run "$h" "$base_path" || { cat "$work/out"; fail "latest install exited non-zero"; }
"$h/.local/bin/axe" --version > /dev/null || fail "installed axe --version"
test -f "$h/.agents/skills/axe/SKILL.md" || fail "skill not installed"
grep -q 'is not on your PATH' "$work/out" || fail "no PATH hint"
tail -n 2 "$work/out" | grep -q 'ask your coding agent to "Set up axe."' || fail "no closing line"
tail -n 1 "$work/out" | grep -q 'Quickstart at https://axe-os.io/docs' || fail "no quickstart line"
echo "ok: latest install"

# 2. A pinned version (without the v) into AXE_INSTALL_DIR, already on PATH.
h=$work/home2
run "$h" "$h/bin:$base_path" AXE_VERSION=9.9.9 AXE_INSTALL_DIR="$h/bin" \
  || { cat "$work/out"; fail "pinned install exited non-zero"; }
"$h/bin/axe" --version > /dev/null || fail "pinned axe --version"
! grep -q 'is not on your PATH' "$work/out" || fail "PATH hint with the dir on PATH"
echo "ok: AXE_VERSION and AXE_INSTALL_DIR"

# 3. A checksum mismatch aborts before installing anything.
h=$work/home3
awk '/linux/ { $1 = sprintf("%064d", 0) } { print $1 "  " $2 }' \
  "$rel/download/$tag/SHA256SUMS" > "$rel/latest/download/SHA256SUMS"
if run "$h" "$base_path"; then cat "$work/out"; fail "bad checksum did not fail"; fi
grep -q 'checksum mismatch' "$work/out" || { cat "$work/out"; fail "no checksum message"; }
test ! -e "$h/.local/bin/axe" || fail "installed despite a bad checksum"
cp "$rel/download/$tag/SHA256SUMS" "$rel/latest/download/SHA256SUMS"
echo "ok: bad checksum aborts"

# 4. An unsupported platform gets the cargo fallback and a non-zero exit.
h=$work/home4
fake=$work/fake-uname
mkdir -p "$fake"
cat > "$fake/uname" <<'EOF'
#!/bin/sh
case "$1" in -s) echo Linux ;; -m) echo aarch64 ;; esac
EOF
chmod 755 "$fake/uname"
if run "$h" "$fake:$base_path"; then cat "$work/out"; fail "unsupported platform did not fail"; fi
grep -q "cargo install --locked --git https://github.com/popodidi/axe --tag $tag axe-os" "$work/out" \
  || { cat "$work/out"; fail "no cargo fallback"; }
test ! -e "$h/.local/bin/axe" || fail "installed on an unsupported platform"
echo "ok: unsupported platform"

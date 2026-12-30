#!/usr/bin/env bash
# Stamp the post-tag checksums into the packaging recipes.
#
#   stamp-release.sh VERSION TARBALL_SHA256 PACKAGES_SHA256 X86_64_SHA256 AARCH64_SHA256 [NIX_SRC_HASH]
#
# A checksum cannot exist before the artifact it sums, so this is the one part of
# a release that has to follow the tag. Versions are NOT touched: they go in the
# release commit (stamp-version.sh). This refuses recipes that name a different
# version, because that means main has already moved on to the next release.
#
# publish.yml runs it after every Release run; it can be run by hand with the
# same arguments: the sums of the tag's tarball, of the release's
# carrel-blood-packages.tar.xz and of its two musl archives, and the hash nix
# printed for `src`. The toolchain's sums are not stamped: they are those of
# blood/toolchain.sha256, whatever Carrel's version.
set -euo pipefail
[ $# -eq 5 ] || [ $# -eq 6 ] || {
  echo "usage: $0 VERSION TARBALL_SHA256 PACKAGES_SHA256 X86_64_SHA256 AARCH64_SHA256 [NIX_SRC]" >&2
  exit 2
}
. "$(dirname "$0")/lib.sh"
want=$1 nix_src=${6:-}
export T=$2 P=$3 X=$4 A=$5 N=$nix_src
for s in "$T" "$P" "$X" "$A"; do [[ $s =~ ^[0-9a-f]{64}$ ]] || die "not a sha256: '$s'"; done
[ -z "$N" ] || [[ $N =~ ^sha256-[A-Za-z0-9+/]{43}=$ ]] || die "not an SRI sha256: '$N'"
cd "$(at contrib/packaging)"
for f in PKGBUILD-carrel PKGBUILD-carrel-bin; do
  v=$(sed -n 's/^pkgver=//p' "$f")
  [ "$v" = "$want" ] || { echo "$f is at $v, not $want; refusing to stamp" >&2; exit 3; }
done
v=$(sed -n 's/^  version = "\([^"]*\)".*/\1/p' carrel-package.nix | head -1)
[ "$v" = "$want" ] || { echo "carrel-package.nix is at $v, not $want; refusing to stamp" >&2; exit 3; }

# Each edit must land once: a recipe whose shape changed would otherwise be left
# unstamped with nothing said.
edit() { perl -0777 -i -pe '$n += '"$2"'; END { exit($n != 1) }' "$1" || die "$1 did not take its checksum: has its shape changed?"; }
edit PKGBUILD-carrel 's/^(sha256sums=\(\x27)[0-9a-f]{64}(\x27\s+\x27)[0-9a-f]{64}\x27/$1$ENV{T}$2$ENV{P}\x27/m'
edit SRCINFO-carrel 's/^(\tsha256sums = )[0-9a-f]{64}(\n\tsha256sums = )[0-9a-f]{64}$/$1$ENV{T}$2$ENV{P}/m'
edit PKGBUILD-carrel-bin 's/^(sha256sums_x86_64=\(\x27)[0-9a-f]{64}/$1$ENV{X}/m'
edit PKGBUILD-carrel-bin 's/^(sha256sums_aarch64=\(\x27)[0-9a-f]{64}/$1$ENV{A}/m'
# nix wants the same sum in base64.
P64=sha256-$(perl -MMIME::Base64 -e 'print encode_base64(pack("H*", $ENV{P}), "")')
export P64
edit carrel-package.nix 's/(carrel-blood-packages\.tar\.xz";\n\s*hash = )[^;]*;/$1"$ENV{P64}";/'
[ -z "$N" ] || edit carrel-package.nix 's/(tag = "v\$\{finalAttrs\.version\}";\n\s*hash = )[^;]*;/$1"$ENV{N}";/'
echo "stamped $want"

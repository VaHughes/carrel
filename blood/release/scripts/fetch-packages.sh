#!/usr/bin/env bash
# Writes the Blood packages Carrel is built with to one archive, for a build
# without a network.
#
#   fetch-packages.sh OUT.tar.xz
#
# To use it, unpack it in a new folder and build with BLOOD_PKG_CACHE set to that
# folder and BLOOD_OFFLINE=1; build.sh does both given CARREL_PACKAGES=ARCHIVE.
# Blood checks each package against blood/package.lock by its hash either way.
# The archive depends on the lock file and nothing else, to the byte.
set -euo pipefail
out=${1:?usage: fetch-packages.sh OUT.tar.xz}
case $out in /*) ;; *) out=$PWD/$out ;; esac
. "$(dirname "$0")/lib.sh"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/cache"
(cd blood && BLOOD_PKG_CACHE="$work/cache" BLOOD_TOOLCHAIN=local blood pkg fetch >&2)
# The clones it was read from, and lock files: neither is needed to build.
rm -rf "$work/cache/git"
find "$work/cache" -name '*.lock' -delete
mkdir -p "$(dirname "$out")"
# GNU tar, as --sort is its own.
tar=tar; command -v gtar >/dev/null && tar=gtar
$tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u+rwX,go+rX,go-w \
  --format=gnu -C "$work/cache" -cf - . | xz -9e -T1 >"$out"

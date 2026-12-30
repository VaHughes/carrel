#!/usr/bin/env bash
# Puts the pinned Blood toolchain in a folder and prints that folder.
#
#   install-toolchain.sh DIR [ARCHIVE]
#
# Blood unpacks and runs from anywhere, so there is nothing else to install:
# put DIR on PATH. With ARCHIVE nothing is downloaded. Either way the archive
# must have the SHA-256 in blood/toolchain.sha256, which was taken by hand from
# the release; a new version changes blood/workspace.blood, blood/package.lock
# and that file together.
set -euo pipefail
dir=${1:?usage: install-toolchain.sh DIR [ARCHIVE]}
case $dir in /*) ;; *) dir=$PWD/$dir ;; esac
archive=${2:-}
case $archive in '' | /*) ;; *) archive=$PWD/$archive ;; esac
. "$(dirname "$0")/lib.sh"

case $(uname -s)-$(uname -m) in
Linux-x86_64) host=linux-x86_64 ;;
Linux-aarch64 | Linux-arm64) host=linux-arm64 ;;
Darwin-arm64) host=macos-arm64 ;;
*) die "Blood $toolchain has no toolchain for $(uname -s) on $(uname -m)" ;;
esac
name=blood-$toolchain-$host.tar.gz
want=$(awk -v n="$name" '$2 == n { print $1 }' blood/toolchain.sha256)
[ -n "$want" ] || die "blood/toolchain.sha256 has no $name"

if [ -e "$dir/blood" ]; then
  [ "$(cat "$dir/.archive-sha256" 2>/dev/null)" = "$want" ] || die "$dir holds another toolchain; delete it first"
  echo "$dir"
  exit 0
fi
mkdir -p "$dir"
if [ -z "$archive" ]; then
  archive=$dir/$name
  trap 'rm -f "$archive"' EXIT
  curl -fsSL --proto '=https' --retry 3 -A Mozilla/5.0 -o "$archive" \
    "https://github.com/anomalyco/blood/releases/download/v$toolchain/$name"
fi
got=$(sha256 "$archive" | cut -d' ' -f1)
[ "$got" = "$want" ] || die "$name has the SHA-256 $got, not $want"
tar xzf "$archive" -C "$dir" --no-same-owner
[ -x "$dir/blood" ] || die "$name holds no blood"
echo "$want" >"$dir/.archive-sha256"
echo "$dir"

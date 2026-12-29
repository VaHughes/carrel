#!/usr/bin/env bash
# Sets Carrel's version everywhere it is written down, for the release commit.
#
#   stamp-version.sh YYYY.M.D
#
# blood/VERSION is the one source. This writes it, makes the two generated files
# that carry it into the programs again, and stamps the man pages, dist.toml and
# the recipes. check-packaging.sh fails on any that differs. What it leaves is
# the changelogs, CHANGELOG.md's and the spec's, which want words, and the
# checksums, which want the tag: stamp-release.sh.
set -euo pipefail
. "$(dirname "$0")/lib.sh"
new=${1:?usage: stamp-version.sh YYYY.M.D}
# No leading zeros: cargo-style versions refuse them, and every tag is without.
[[ $new =~ ^20[0-9]{2}\.[1-9][0-9]?\.[1-9][0-9]?$ ]] || die "'$new' is not a version like 2026.12.9"
IFS=. read -r y m d <<<"$new"
day=$(printf '%04d-%02d-%02d' "$y" "$m" "$d")

# perl and not sed -i, which is not the same command on a Mac.
edit() { # FILE EXPRESSION
  local f; f=$(at "$1")
  V=$new D=$day perl -i -pe '$n += '"$2"'; END { exit !$n }' "$f" || die "$f has no version to stamp: has its shape changed?"
}
echo "$new" >blood/VERSION
python3 -I blood/carrel/tools/gen_pages.py >/dev/null
python3 -I blood/carrel_gtk/tools/gen_data.py >/dev/null
edit dist.toml 's/^version = ".*"/version = "$ENV{V}"/'
for page in contrib/carrel.1 contrib/carrel-gtk.1; do
  edit $page 's/^(\.TH \S+ 1) "[^"]*" "carrel [^"]*"/$1 "$ENV{D}" "carrel $ENV{V}"/'
done
edit contrib/packaging/PKGBUILD-carrel 's/^pkgver=.*/pkgver=$ENV{V}/'
edit contrib/packaging/PKGBUILD-carrel-bin 's/^pkgver=.*/pkgver=$ENV{V}/'
edit contrib/packaging/carrel.spec 's/^(Version:\s*).*/$1$ENV{V}/'
edit contrib/packaging/carrel-package.nix 's/^(  version = )".*"/$1"$ENV{V}"/'
# .SRCINFO is a flattened PKGBUILD: the version stands in its sources too.
edit contrib/packaging/SRCINFO-carrel 's/^(\tpkgver = ).*/$1$ENV{V}/'
edit contrib/packaging/SRCINFO-carrel 's{^(\tsource = carrel-)[0-9.]+(\.tar\.gz::.*/archive/v)[0-9.]+(\.tar\.gz)}{$1$ENV{V}$2$ENV{V}$3}'
edit contrib/packaging/SRCINFO-carrel 's{^(\tsource = carrel-blood-packages-)[0-9.]+(\.tar\.xz::.*/download/v)[0-9.]+/}{$1$ENV{V}$2$ENV{V}/}'
edit contrib/packaging/SRCINFO-carrel 's/^(\tnoextract = carrel-blood-packages-)[0-9.]+(\.tar\.xz)/$1$ENV{V}$2/'
echo "stamped $new; now CHANGELOG.md and %changelog in carrel.spec"

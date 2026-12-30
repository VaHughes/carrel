#!/usr/bin/env bash
# Builds Carrel.
#
#   build.sh [--desktop] [--dev] [--target TRIPLE] [-o FILE]
#   build.sh --dist        as dist calls it: for $CARGO_DIST_TARGET, to ./carrel
#
# Without --desktop, the terminal reader; with it, the GTK one, which wants
# GTK 4.10 and WebKitGTK 6 and their development files, and a build for this
# system. Writes target/blood/carrel or carrel-gtk, or FILE. The desktop reader
# has a library too, which WebKit loads: it is put beside the program, in
# carrel-gtk-page/VERSION.
#
# Needs the Blood that blood/workspace.blood pins, on PATH (install-toolchain.sh)
# or already known to `blood`, and Clang 16 or later. The same source, Blood,
# Clang and C library give the same program, to the byte.
#
#   CARREL_PACKAGES=ARCHIVE   build without a network, from the archive
#                             fetch-packages.sh writes
#   BLOOD_CPU=native          build for this processor; the default runs on any
set -euo pipefail
start=$PWD
. "$(dirname "$0")/lib.sh"

entry=program.main name=carrel mode=--release out='' target=()
while [ $# -gt 0 ]; do
  case $1 in
  --desktop) entry=carrel_gtk.main name=carrel-gtk ;;
  --dev) mode=--dev ;;
  --target) target=(--target "${2:?--target wants a triple}"); shift ;;
  --dist) target=(--target "${CARGO_DIST_TARGET:?--dist is for dist, which sets CARGO_DIST_TARGET}"); out=$root/carrel ;;
  -o) out=${2:?-o wants a file}; shift ;;
  -h | --help) sed -n '2,/^set -/{/^set -/d;s/^# \{0,1\}//;p;}' "$here/build.sh"; exit 0 ;;
  *) die "unknown option $1" ;;
  esac
  shift
done
case $out in '') out=$root/target/blood/$name ;; /*) ;; *) out=$start/$out ;; esac
[ "$name" = carrel ] || [ ${#target[@]} -eq 0 ] || die "the desktop reader is built for this system only"

ready_blood

cd blood
for f in carrel/src/pages.blood carrel_gtk/src/data.blood; do
  grep -F "VERSION: str = \"$version\"" "$f" >/dev/null || die "blood/$f is not at $version: run stamp-version.sh"
done
mkdir -p "$(dirname "$out")"
blood build "$entry" "$mode" --frozen ${target[@]+"${target[@]}"} -o "$out"
if [ "$name" = carrel-gtk ]; then
  library=$(dirname "$out")/carrel-gtk-page
  rm -rf "$library"
  mkdir -p "$library/$version"
  blood build carrel_page "$mode" --emit cdylib --frozen -o "$library/$version/libcarrel_page.so"
fi

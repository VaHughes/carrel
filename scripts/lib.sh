# Sourced by the other scripts: where the repository is, and what is in it.
#
# Until the Rust is gone these scripts and what they read stand in blood/release,
# which mirrors the repository; afterwards in the repository itself. `at PATH`
# is the file at PATH, from blood/release while there is one there.

die() { printf '%s: %s\n' "$(basename "$0")" "$1" >&2; exit 1; }

# Named from where the caller stands, so before anything moves.
case ${CARREL_PACKAGES:-} in '' | /*) ;; *) CARREL_PACKAGES=$PWD/$CARREL_PACKAGES ;; esac

here=$(cd -P "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$here
while [ ! -f "$root/blood/VERSION" ]; do
  [ "$root" != / ] || die "no blood/VERSION above $here"
  root=$(dirname "$root")
done
cd "$root"

at() { if [ -e "blood/release/$1" ]; then echo "blood/release/$1"; else echo "$1"; fi; }

version=$(cat blood/VERSION)
[[ $version =~ ^20[0-9]{2}\.[0-9]{1,2}\.[0-9]{1,2}$ ]] || die "blood/VERSION holds '$version'"
toolchain=$(sed -n 's/.*toolchain: "\([0-9.]*\)".*/\1/p' blood/workspace.blood)
[ -n "$toolchain" ] || die "blood/workspace.blood pins no toolchain"

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }

# Finds the pinned Blood and the packages Carrel is built with. CARREL_PACKAGES
# names an archive fetch-packages.sh wrote, for a build without a network;
# without it Blood's own cache is used, and filled first.
ready_blood() {
  command -v blood >/dev/null || die "blood is not on PATH: see install-toolchain.sh"
  local found
  found=$(cd blood && blood --version | awk '{ print $2; exit }')
  [ "$found" = "$toolchain" ] || die "blood is $found; Carrel is built with $toolchain"
  # Blood's default is x86-64-v3 (AVX2), armv8.2 or apple-m1, and such a program
  # stops on an older processor with "illegal instruction".
  export BLOOD_CPU=${BLOOD_CPU:-generic}
  if [ -n "${CARREL_PACKAGES:-}" ]; then
    BLOOD_PKG_CACHE=$(mktemp -d)
    trap 'rm -rf "$BLOOD_PKG_CACHE"' EXIT
    tar xJf "$CARREL_PACKAGES" -C "$BLOOD_PKG_CACHE" || die "cannot unpack $CARREL_PACKAGES"
    export BLOOD_PKG_CACHE BLOOD_OFFLINE=1
  elif [ -z "${BLOOD_OFFLINE:-}" ]; then
    (cd blood && blood pkg fetch >/dev/null)
  fi
}

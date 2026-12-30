#!/usr/bin/env bash
# Installs what build.sh built, with everything that goes with it.
#
#   install.sh [--desktop] [--from DIR]
#
# Every source recipe calls this, so there is one list of what Carrel is made
# of. Without --desktop it installs `carrel`; with it, `carrel-gtk`, which can
# be a package of its own. It never makes Carrel anyone's default reader.
#
#   DESTDIR=   put before every path                PREFIX=/usr/local
#   BINDIR, DATADIR, MANDIR, LICENSEDIR, BASHDIR, ZSHDIR, FISHDIR
#   --from     the folder the program is in (target/blood)
#
# The desktop reader looks for its library in ../lib from its own folder, so with
# --desktop BINDIR is a folder of PREFIX, whatever it is called.
set -euo pipefail
start=$PWD
. "$(dirname "$0")/lib.sh"
desktop='' from=target/blood
while [ $# -gt 0 ]; do
  case $1 in
  --desktop) desktop=1 ;;
  --from) from=$(cd "$start" && cd "${2:?--from wants a folder}" && pwd); shift ;;
  -h | --help) sed -n '2,/^set -/{/^set -/d;s/^# \{0,1\}//;p;}' "$here/install.sh"; exit 0 ;;
  *) die "unknown option $1" ;;
  esac
  shift
done

prefix=${PREFIX:-/usr/local}
bin=${BINDIR:-$prefix/bin}
data=${DATADIR:-$prefix/share}
man=${MANDIR:-$data/man}
package=carrel; [ -z "$desktop" ] || package=carrel-gtk
licenses=${LICENSEDIR:-$data/licenses/$package}

put() { # MODE FILE PATH
  [ -f "$2" ] || die "no $2"
  mkdir -p "$(dirname "${DESTDIR:-}$3")"
  install -m "$1" "$2" "${DESTDIR:-}$3"
}
put 755 "$from/$package" "$bin/$package"
put 644 "$(at "contrib/$package.1")" "$man/man1/$package.1"
if [ -z "$desktop" ]; then
  put 644 "$(at contrib/carrel.desktop)" "$data/applications/carrel.desktop"
  put 644 "$(at contrib/completions/carrel.bash)" "${BASHDIR:-$data/bash-completion/completions}/carrel"
  put 644 "$(at contrib/completions/carrel.zsh)" "${ZSHDIR:-$data/zsh/site-functions}/_carrel"
  put 644 "$(at contrib/completions/carrel.fish)" "${FISHDIR:-$data/fish/vendor_completions.d}/carrel.fish"
  put 644 "$(at contrib/carrel.png)" "$data/icons/hicolor/256x256/apps/carrel.png"
else
  put 755 "$from/carrel-gtk-page/$version/libcarrel_page.so" "$prefix/lib/carrel-gtk/$version/libcarrel_page.so"
  put 644 "$(at contrib/org.carrel.Reader.desktop)" "$data/applications/org.carrel.Reader.desktop"
  # Its own copy under its own name, so that the two packages share no file.
  put 644 "$(at contrib/carrel.png)" "$data/icons/hicolor/256x256/apps/org.carrel.Reader.png"
fi
for f in LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES; do put 644 "$(at $f)" "$licenses/$f"; done

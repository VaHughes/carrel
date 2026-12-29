#!/usr/bin/env bash
# Repack a release archive as a Debian package.
#
#   build-deb.sh carrel-x86_64-unknown-linux-musl.tar.xz  [OUTDIR]
#   build-deb.sh carrel-aarch64-unknown-linux-musl.tar.xz [OUTDIR]
#
# Writes carrel_<version>-1_<amd64|arm64>.deb into OUTDIR (default
# target/debian). Needs dpkg-deb; compiles nothing.
#
# The program in the .deb is the one the shell installer and `carrel-bin` ship,
# byte for byte. Only the musl archives are accepted: they are static, so the
# package depends on nothing and one .deb serves every supported Debian and
# Ubuntu. There are no maintainer scripts: carrel never makes itself anyone's
# default reader, and desktop-file-utils' own trigger refreshes the menus.
set -euo pipefail
archive=$(realpath "${1:?usage: build-deb.sh ARCHIVE.tar.xz [OUTDIR]}")
out=$(realpath -m "${2:-target/debian}")
. "$(dirname "$0")/lib.sh"
command -v dpkg-deb >/dev/null || die "dpkg-deb is not on PATH"

name=$(basename "$archive")
case $name in
carrel-x86_64-unknown-linux-musl.tar.xz) arch=amd64 ;;
carrel-aarch64-unknown-linux-musl.tar.xz) arch=arm64 ;;
*) die "$name is not a musl Linux release archive (x86_64 or aarch64)" ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/in" "$work/deb" "$work/deb/DEBIAN"
tar xf "$archive" -C "$work/in" --strip-components=1

# The tree and the archive must be the same release: the version of the .deb is
# blood/VERSION, its contents are the archive's. The man page's .TH line can be
# read whatever the architecture.
man_ver=$(sed -n 's/^\.TH .* "carrel \([^"]*\)".*/\1/p' "$work/in/carrel.1" | head -1)
[ "$man_ver" = "$version" ] || die "$name is carrel ${man_ver:-?}, this checkout is $version: check out the matching tag"

put() { # MODE NAME PATH
  [ -f "$work/in/$2" ] || die "$name has no $2: has dist-workspace.toml's include list changed?"
  install -D -m "$1" "$work/in/$2" "$work/deb/$3"
}
# Debian policy 12.1: `gzip -9n`, no name and no time, so it is reproducible.
gzip -9n "$work/in/carrel.1"
put 755 carrel usr/bin/carrel
put 644 carrel.1.gz usr/share/man/man1/carrel.1.gz
put 644 carrel.bash usr/share/bash-completion/completions/carrel
put 644 carrel.zsh usr/share/zsh/vendor-completions/_carrel
put 644 carrel.fish usr/share/fish/vendor_completions.d/carrel.fish
put 644 carrel.desktop usr/share/applications/carrel.desktop
put 644 carrel.png usr/share/icons/hicolor/256x256/apps/carrel.png
for f in LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES; do put 644 $f usr/share/doc/carrel/$f; done

license=$(sed -n 's/^license = "\(.*\)"$/\1/p' "$(at dist.toml)")
[ -n "$license" ] || die "dist.toml names no license"
cat >"$work/deb/usr/share/doc/carrel/copyright" <<END
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: carrel
Source: https://github.com/VaHughes/carrel

Files: *
Copyright: Joshua Hughes, and those THIRD-PARTY-NOTICES names
License: $license
 Carrel's own code is under MIT or Apache-2.0, at your choice: LICENSE-MIT and
 LICENSE-APACHE beside this file. The code and data of others in it are under the
 licenses in THIRD-PARTY-NOTICES, also beside this file.
END
(cd "$work/deb" && find usr -type f | LC_ALL=C sort | xargs md5sum) >"$work/deb/DEBIAN/md5sums"
maintainer=$(sed -n 's/^# Maintainer: //p' "$(at contrib/packaging/PKGBUILD-carrel)")
cat >"$work/deb/DEBIAN/control" <<END
Package: carrel
Version: $version-1
Architecture: $arch
Section: text
Priority: optional
Maintainer: $maintainer
Homepage: https://github.com/VaHughes/carrel
Installed-Size: $(du -sk --apparent-size "$work/deb/usr" | cut -f1)
Description: A quiet place to read your markdown
 carrel is a markdown reader for the terminal, not an editor. Search survives
 reflow and resize, tables too wide for the window turn into cards, and
 diagrams, math and images render in place. It reads files, directories and
 piped input, and works with the mouse as well as the keyboard.
END
find "$work/deb" -type d -exec chmod 755 {} +
chmod 644 "$work/deb/DEBIAN"/* "$work/deb/usr/share/doc/carrel/copyright"
# The same archive gives the same package: its times are the program's.
SOURCE_DATE_EPOCH=$(stat -c %Y "$work/in/carrel")
export SOURCE_DATE_EPOCH
find "$work/deb" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
mkdir -p "$out"
dpkg-deb --root-owner-group -Zxz --build "$work/deb" "$out/carrel_$version-1_$arch.deb"

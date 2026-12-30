#!/usr/bin/env bash
# Will what we publish still work for the person downstream?
#
#   check-packaging.sh                  the recipes, the notices, the versions and
#                                       the pins against each other. CI runs it on
#                                       every push; it needs no network.
#   check-packaging.sh ARCHIVE.tar.xz   carrel-bin and the .deb against a REAL
#                                       release archive, and the archive itself.
#   check-packaging.sh PACKAGE.deb      a built .deb. deb.yml runs it before
#                                       uploading.
#
# Nothing else builds most of the recipes before a user does. carrel-bin once
# named five files the archive did not hold, and .SRCINFO a tag two releases old.
#
# dist FLATTENS every `include` entry to the archive root, so `contrib/carrel.1`
# arrives as `carrel.1`. Recipes must use the flat names.
set -uo pipefail
given=${1:-}
case $given in '' | /*) ;; *) given=$PWD/$given ;; esac
. "$(dirname "$0")/lib.sh"

fail=0
note() { printf '  \033[31m✗\033[0m %s\n' "$1"; fail=1; }
ok() { printf '  \033[32m✓\033[0m %s\n' "$1"; }
same() { if [ -n "$2" ] && [ "$2" = "$3" ]; then ok "$1: $2"; else note "$1 is '$2', not '$3'"; fi; } # WHAT IS WANTED
has() { if grep -F -- "$2" "$1" >/dev/null; then ok "$(basename "$1") $3"; else note "$(basename "$1") does not: it $3"; fi; } # FILE TEXT WHAT

command -v python3 >/dev/null || die "this needs python3"
P=$(at contrib/packaging)
DIST=$(at dist-workspace.toml)
BIN=$P/PKGBUILD-carrel-bin SRC=$P/PKGBUILD-carrel INFO=$P/SRCINFO-carrel SPEC=$P/carrel.spec NIX=$P/carrel-package.nix
DEB=$here/build-deb.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

deb='' archive=''
case $given in '') ;; *.deb) deb=$given ;; *) archive=$given ;; esac

# --- what is in a release archive -------------------------------------------
if [ -n "$archive" ]; then
  echo "$(basename "$archive")"
  tar tvf "$archive" >"$tmp/listing" 2>/dev/null || { note "cannot read $archive"; exit 1; }
  top=$(basename "$archive" .tar.xz)
  others=$(awk '{ print $NF }' "$tmp/listing" | grep -v "^$top/" || true)
  if [ -z "$others" ]; then ok "everything is in $top/"; else note "outside $top/: $others"; fi
  present=$(awk '{ print $NF }' "$tmp/listing" | sed "s|^$top/||" | grep -v '^$' | sort -u)
  mode=$(awk -v f="$top/carrel" '$NF == f { print $1 }' "$tmp/listing")
  same "carrel's mode" "$mode" -rwxr-xr-x
  man_ver=$(tar xOf "$archive" "$top/carrel.1" 2>/dev/null | sed -n 's/^\.TH .* "carrel \([^"]*\)".*/\1/p')
  same "its man page's version" "$man_ver" "$version"
else
  echo "a release archive, from $DIST"
  included=$(sed -n '/^include = \[/,/\]/p' "$DIST" | grep -oE '"[^"]+"' | tr -d '"')
  for f in $included README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE; do
    if [ -s "$(at "$f")" ]; then ok "$f"; else note "$f is to be in it, and is not in the tree"; fi
  done
  present=$(printf '%s\n' carrel README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE $included | sed 's|.*/||' | sort -u)
fi

echo
echo "what is repacked from it"
wanted=$(sed -n 's|.*install -Dm[0-9]* "\$dir/\([^"]*\)".*|\1|p' "$BIN" | sort -u)
debwanted=$(sed -n 's/^put [0-7]* \([^$ ]*\) .*/\1/p; s/^for f in \(.*\); do put .*/\1/p' "$DEB" | tr ' ' '\n' | sed 's/\.1\.gz$/.1/' | sort -u)
[ "$(wc -w <<<"$wanted")" -ge 10 ] || note "$BIN installs only: $wanted. Has its shape changed?"
[ "$(wc -w <<<"$debwanted")" -ge 10 ] || note "build-deb.sh packs only: $debwanted. Has its shape changed?"
for f in $(sort -u <<<"$wanted"$'\n'"$debwanted"); do
  who=$( { grep -xF "$f" <<<"$wanted" >/dev/null && echo carrel-bin; grep -xF "$f" <<<"$debwanted" >/dev/null && echo ".deb"; } | paste -sd' ')
  if grep -xF "$f" <<<"$present" >/dev/null; then ok "$f ($who)"; else note "$f: $who installs it, the archive does not hold it"; fi
done
# And the other way: what goes with the program has to reach its users.
for f in $present; do
  case $f in README.md | CHANGELOG.md) continue ;; esac
  for who in "carrel-bin:$wanted" ".deb:$debwanted"; do
    grep -xF "$f" <<<"${who#*:}" >/dev/null || note "$f is in the archive, and ${who%%:*} leaves it out"
  done
done

# --- a built .deb -----------------------------------------------------------
if [ -n "$deb" ]; then
  echo
  echo "$(basename "$deb")"
  # dpkg-deb where it exists; `ar` elsewhere.
  if command -v dpkg-deb >/dev/null; then
    dpkg-deb --ctrl-tarfile "$deb" >"$tmp/control.tar" && dpkg-deb --fsys-tarfile "$deb" >"$tmp/data.tar"
  else
    for part in control data; do
      member=$(ar t "$deb" | grep "^$part\.tar") || break
      ar p "$deb" "$member" >"$tmp/$part.raw"
      case $member in *.xz) xz -dc "$tmp/$part.raw" ;; *.zst) zstd -dcq "$tmp/$part.raw" ;; *.gz) gzip -dc "$tmp/$part.raw" ;; *) cat "$tmp/$part.raw" ;; esac >"$tmp/$part.tar"
    done
  fi
  tar tf "$tmp/control.tar" >/dev/null 2>&1 && tar tf "$tmp/data.tar" >/dev/null 2>&1 || { note "cannot read $deb"; exit 1; }
  tar xOf "$tmp/control.tar" ./control >"$tmp/control"
  field() { sed -n "s/^$1: *//p" "$tmp/control" | head -1; }
  same Package "$(field Package)" carrel
  same Version "$(field Version)" "$version-1"
  case $(field Architecture) in amd64 | arm64) ok "Architecture: $(field Architecture)" ;; *) note "Architecture is '$(field Architecture)'" ;; esac
  # Static: a dependency here means a dynamic program got packaged, which would
  # install and then fail to start on an older system.
  if [ -z "$(field Depends)" ]; then ok "no Depends"; else note "Depends: $(field Depends): a static program needs nothing"; fi
  # Carrel never makes itself the default reader. Both lists say what may be
  # there, as a list of what may not cannot be complete.
  extra=$(tar tf "$tmp/control.tar" | sed 's|^\./||' | grep -vxE '|control|md5sums' | paste -sd' ')
  if [ -z "$extra" ]; then ok "no maintainer scripts, triggers or conffiles"; else note "its control archive also holds: $extra"; fi
  sed -n 's/^put \([0-7]*\) [^$ ]* \(usr[^ ]*\)$/\1 \2/p' "$DEB" >"$tmp/allowed"
  for f in LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES copyright; do echo "644 usr/share/doc/carrel/$f"; done >>"$tmp/allowed"
  tar --numeric-owner -tvf "$tmp/data.tar" | sed 's| \./| |; s|/$||' >"$tmp/listing"
  while read -r mode path; do
    want=$([ "$mode" = 755 ] && echo '-rwxr-xr-x 0/0' || echo '-rw-r--r-- 0/0')
    got=$(awk -v p="$path" '$NF == p { print $1, $2 }' "$tmp/listing")
    if [ "$got" = "$want" ]; then ok "$path"; else note "$path is '$got', not '$want'"; fi
  done <"$tmp/allowed"
  while read -r mode owner _ _ _ path; do
    [ -n "$path" ] && [ "$path" != . ] || continue
    case $mode in
    -*) awk -v p="$path" '$2 == p { f = 1 } END { exit !f }' "$tmp/allowed" ;;
    d*) awk -v p="$path/" 'index($2, p) == 1 { f = 1 } END { exit !f }' "$tmp/allowed" ;;
    *) false ;;
    esac || note "$path ($mode) is in the package and nothing names it"
  done <"$tmp/listing"
  # `gzip -9n`: no name, no time, best compression.
  gz=$(tar xOf "$tmp/data.tar" ./usr/share/man/man1/carrel.1.gz | od -An -tu1 -N9 | tr -s ' ')
  same "the man page's gzip header" "$gz" " 31 139 8 0 0 0 0 0 2"
fi

# --- one version ------------------------------------------------------------
echo
echo "blood/VERSION, $version"
if python3 -I blood/carrel/tools/gen_pages.py --check >/dev/null 2>&1; then ok "carrel's own"; else note "blood/carrel/src/pages.blood is stale: run stamp-version.sh"; fi
if python3 -I blood/carrel_gtk/tools/gen_data.py --check >/dev/null 2>&1; then ok "carrel-gtk's own"; else note "blood/carrel_gtk/src/data.blood is stale: run stamp-version.sh"; fi
same dist.toml "$(sed -n 's/^version = "\(.*\)"$/\1/p' "$(at dist.toml)")" "$version"
for page in carrel carrel-gtk; do
  same "$page.1" "$(sed -n 's/^\.TH .* "carrel \([^"]*\)".*/\1/p' "$(at "contrib/$page.1")")" "$version"
done
same PKGBUILD-carrel "$(sed -n 's/^pkgver=//p' "$SRC")" "$version"
same PKGBUILD-carrel-bin "$(sed -n 's/^pkgver=//p' "$BIN")" "$version"
same carrel.spec "$(sed -n 's/^Version: *//p' "$SPEC")" "$version"
same "carrel.spec's newest %changelog entry" "$(sed -n '/^%changelog/,$s/^\* .* - \([0-9.]*\)-[0-9]*$/\1/p' "$SPEC" | head -1)" "$version"
same carrel-package.nix "$(sed -n 's/^  version = "\(.*\)";$/\1/p' "$NIX")" "$version"

# --- every flag, wherever flags are listed ----------------------------------
echo
echo "the flags of carrel --help"
flags=$(grep -oE '(^|[ ,|[(])--[a-z][a-z-]*' blood/carrel/text/usage.txt | grep -oE -- '--[a-z-]+' | sort -u)
[ "$(wc -w <<<"$flags")" -ge 8 ] || note "blood/carrel/text/usage.txt names only: $flags. Has its shape changed?"
for f in contrib/carrel.1 contrib/completions/carrel.bash contrib/completions/carrel.zsh contrib/completions/carrel.fish; do
  missing=
  for flag in $flags; do
    # A man page writes \-\-flag, and fish's completions `-l flag`.
    sed 's/\\-/-/g; s/-l \([a-z]\)/--\1/g' "$(at "$f")" | grep -E -- "$flag([^a-z-]|\$)" >/dev/null || missing="$missing $flag"
  done
  if [ -z "$missing" ]; then ok "$f"; else note "$f lacks:$missing"; fi
done

# --- what the man page has to say -------------------------------------------
echo
echo "the man page and the README, against what the program does"
mkdir -p "$tmp/pages/contrib"
cp contrib/carrel.1 "$tmp/pages/contrib/"
cp README.md "$tmp/pages/"
# Until the switch what will be published is the page with its patch.
if [ -d blood/release ]; then
  for p in man readme; do (cd "$tmp/pages" && git apply "$here/../patches/$p.patch") || note "$p.patch does not apply"; done
fi
python3 -I "$here/man-page.py" "$tmp/pages/contrib/carrel.1" "$tmp/pages/README.md" >"$tmp/said" 2>&1 || echo "man-page.py failed" >>"$tmp/said"
[ -s "$tmp/said" ] || note "man-page.py said nothing"
while IFS= read -r line; do case $line in 'ok '*) ok "${line#ok }" ;; *) note "$line" ;; esac; done <"$tmp/said"

# --- one toolchain ----------------------------------------------------------
echo
echo "Blood $toolchain, which blood/workspace.blood pins"
same "PKGBUILD-carrel" "$(sed -n 's/^_blood=//p' "$SRC")" "$toolchain"
same "carrel.spec" "$(sed -n 's/^%global blood //p' "$SPEC")" "$toolchain"
same "carrel-package.nix" "$(sed -n 's/^  bloodVersion = "\(.*\)";/\1/p' "$NIX")" "$toolchain"
refs=$(sed -n 's|.*ref: "refs/tags/v\(.*\)".*|\1|p' blood/package.lock | sort -u | paste -sd' ')
same "blood/package.lock's packages" "$refs" "$toolchain"
sum() { awk -v n="blood-$toolchain-$1.tar.gz" '$2 == n { print $1 }' blood/toolchain.sha256; }
same "PKGBUILD-carrel, x86_64 sum" "$(sed -n "s/^sha256sums_x86_64=('\(.*\)')/\1/p" "$SRC")" "$(sum linux-x86_64)"
same "PKGBUILD-carrel, aarch64 sum" "$(sed -n "s/^sha256sums_aarch64=('\(.*\)')/\1/p" "$SRC")" "$(sum linux-arm64)"
for h in linux-x86_64 linux-arm64 macos-arm64; do
  same "carrel-package.nix, $h sum" "$(grep -A1 "name = \"$h\";" "$NIX" | sed -n 's/.*sha256 = "\(.*\)";/\1/p')" "$(sum $h)"
done

# --- the source recipes -----------------------------------------------------
echo
echo "what install.sh installs, which the source recipes package"
mkdir "$tmp/built"; printf x >"$tmp/built/carrel"; cp "$tmp/built/carrel" "$tmp/built/carrel-gtk"
mkdir -p "$tmp/built/carrel-gtk-page/$version"; cp "$tmp/built/carrel" "$tmp/built/carrel-gtk-page/$version/libcarrel_page.so"
for set in carrel: carrel-gtk:--desktop; do
  name=${set%%:*} option=${set#*:}
  if DESTDIR=$tmp/$name PREFIX=/usr "$here/install.sh" $option --from "$tmp/built" 2>"$tmp/err"; then
    ok "$name: $(find "$tmp/$name" -type f | wc -l | tr -d ' ') files"
  else
    note "install.sh $option: $(cat "$tmp/err")"
    continue
  fi
  # The spec lists files and rpm fails on one too few or too many, but only COPR
  # runs rpm, after the tag.
  section=files; [ "$name" = carrel ] || section='files gtk'
  sed -n "/^%$section\$/,/^\(%endif\|%changelog\|%if.*\)\$/p" "$SPEC" | sed 's/^%license //' | grep -oE '^%\{_[a-z0-9]+\}[^ ]*' \
    | sed 's|%{_bindir}|/usr/bin|; s|%{_prefix}|/usr|; s|%{_datadir}|/usr/share|; s|%{_mandir}|/usr/share/man|; s|\*$||' | sort >"$tmp/listed"
  (cd "$tmp/$name" && find . -type f | sed 's|^\.||; s|^\(/usr/share/licenses/[^/]*/\).*|\1|; s|^\(/usr/lib/carrel-gtk/\).*|\1|' | sort -u) >"$tmp/installed"
  if cmp -s "$tmp/listed" "$tmp/installed"; then ok "carrel.spec lists just those"; else note "carrel.spec's %$section and install.sh differ: $(diff "$tmp/listed" "$tmp/installed" | grep '^[<>]' | paste -sd' ')"; fi
done
has "$SRC" 'DESTDIR="$pkgdir" PREFIX=/usr scripts/install.sh' "installs with install.sh"
has "$SPEC" 'export DESTDIR=%{buildroot} PREFIX=%{_prefix}' "installs with install.sh"
has "$NIX" 'export PREFIX=$out' "installs with install.sh"
for r in "$SRC" "$SPEC" "$NIX"; do
  has "$r" scripts/test.sh "runs the tests"
  has "$r" CARREL_PACKAGES= "builds without a network"
done

# --- licenses ---------------------------------------------------------------
echo
echo "licenses and notices"
if python3 -I "$here/notices.py" --check >"$tmp/err" 2>&1; then ok "THIRD-PARTY-NOTICES has every notice in blood/"; else note "$(tail -1 "$tmp/err")"; fi
license=$(sed -n 's/^license = "\(.*\)"$/\1/p' "$(at dist.toml)")
same PKGBUILD-carrel "$(sed -n "s/^license=('\(.*\)')\$/\1/p" "$SRC")" "$license"
same PKGBUILD-carrel-bin "$(sed -n "s/^license=('\(.*\)')\$/\1/p" "$BIN")" "$license"
same SRCINFO-carrel "$(sed -n 's/^\tlicense = //p' "$INFO")" "$license"
same carrel.spec "$(sed -n 's/^License: *//p' "$SPEC" | head -1)" "$license"
same "carrel.spec, gtk" "$(sed -n 's/^License: *//p' "$SPEC" | sed -n 2p)" "$license AND OFL-1.1"
# nixpkgs spells licenses its own way.
missing=
for want in mit asl20 bsd3 unicode-30 unicode-dfs-2016 fsfap knuth; do
  sed -n '/with lib.licenses;/,/\]/p' "$NIX" | grep -xE "[[:space:]]*$want" >/dev/null || missing="$missing $want"
done
if [ -z "$missing" ]; then ok "carrel-package.nix covers the expression"; else note "carrel-package.nix lacks:$missing"; fi

# --- .SRCINFO, a flattened PKGBUILD -----------------------------------------
# makepkg expands $pkgver when it writes one, so editing pkgver alone leaves the
# sources at the last tag. Regenerate it: makepkg --printsrcinfo.
echo
echo ".SRCINFO against its PKGBUILD"
bash -c '
  CARCH=x86_64; . "$1"
  printf "pkgver = %s\npkgrel = %s\n" "$pkgver" "$pkgrel"
  for x in "${makedepends[@]}"; do echo "makedepends = $x"; done
  for x in "${depends[@]}"; do echo "depends = $x"; done
  for x in "${options[@]}"; do echo "options = $x"; done
  for x in "${noextract[@]}"; do echo "noextract = $x"; done
  for x in "${source[@]}"; do echo "source = $x"; done
  for x in "${sha256sums[@]}"; do echo "sha256sums = $x"; done
  for a in x86_64 aarch64; do
    declare -n s=source_$a h=sha256sums_$a
    for x in "${s[@]}"; do echo "source_$a = $x"; done
    for x in "${h[@]}"; do echo "sha256sums_$a = $x"; done
  done' _ "$SRC" 2>/dev/null | sort >"$tmp/pkgbuild"
sed 's/^\t//' "$INFO" | grep -E '^(pkgver|pkgrel|makedepends|depends|options|noextract|source(_[a-z0-9_]+)?|sha256sums(_[a-z0-9_]+)?) = ' | sort >"$tmp/srcinfo"
if [ -s "$tmp/pkgbuild" ] && cmp -s "$tmp/pkgbuild" "$tmp/srcinfo"; then
  ok "$(wc -l <"$tmp/srcinfo" | tr -d ' ') lines agree"
else
  note "they differ; run makepkg --printsrcinfo: $(diff "$tmp/pkgbuild" "$tmp/srcinfo" | grep '^[<>]' | paste -sd' ')"
fi

# --- the README's links into this repository --------------------------------
# Absolute, as the README also goes where there is no repository around it.
echo
echo "README links"
if [ -d blood/release ]; then
  ok "not looked at until the switch: the draft is a patch"
else
  bad=$(grep -nP '(\]\(|<img[^>]*\ssrc=")(?!https?:|#|mailto:)' README.md | cut -d: -f1 | paste -sd' ')
  if [ -z "$bad" ]; then ok "every one is absolute"; else note "relative, on lines $bad"; fi
  for f in $(grep -oE 'github(usercontent)?\.com/VaHughes/carrel/(blob/|raw/)?main/[^)"# ]+' README.md | sed 's|.*/main/||' | sort -u); do
    if [ -e "$f" ]; then ok "$f"; else note "README.md links to $f, which is not in the tree"; fi
  done
fi

echo
if [ "$fail" -eq 0 ]; then echo "What we publish matches."; else echo "Something above would break for someone downstream: see the ✗ lines."; fi
exit "$fail"

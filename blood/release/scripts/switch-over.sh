#!/usr/bin/env bash
# Puts everything in blood/release in its place and deletes the Rust.
#
#   switch-over.sh [--rehearsal]
#
# Run in a clean checkout. It stages one change and commits nothing; look at it,
# run the gates (scripts/test.sh --desktop, check-discipline.sh,
# check-packaging.sh) and commit. blood/PORTING.md, "The switch", has the order
# of things before and after. --rehearsal goes on although the port is not
# finished, to try what follows; never commit what it makes.
set -euo pipefail
. "$(dirname "$0")/lib.sh"
rehearsal=
[ "${1:-}" != --rehearsal ] || rehearsal=1
[ -d blood/release/scripts ] || die "already done"
[ -z "$(git status --porcelain)" ] || die "the checkout is not clean"

blood/release/scripts/check-copies.sh
[ -n "$rehearsal" ] || blood/release/scripts/check-discipline.sh
[ -n "$rehearsal" ] || ! grep -rn 'not_ported' blood/carrel/src --include='*.blood' || die "the terminal reader still refuses a screen"

git rm -rq crates frontends Cargo.toml Cargo.lock scripts
git rm -q blood/release/scripts/check-copies.sh blood/release/scripts/switch-over.sh
# Patches before files, as they are made against files that only they change.
for p in blood/release/patches/*.patch; do git apply --index "$p" || die "$p no longer applies: make it again"; done
git rm -rq blood/release/patches
git ls-files -z blood/release | while IFS= read -r -d '' f; do
  to=${f#blood/release/}
  mkdir -p "$(dirname "$to")"
  git mv -f "$f" "$to"
done
rm -rf blood/release
if left=$(git grep -nE '(^|[^a-z])(cargo (build|test|run|clippy|fmt)|crates/carrel[-/]|frontends/|blood/release/)' -- . \
  ':!CHANGELOG.md' ':!docs/STATUS.md' ':(exclude,glob)blood/**/tools/**' ':!blood/PORTING.md' ':(exclude,glob)blood/**/*_tests.blood' ':!scripts/lib.sh' ':!scripts/notices.py' ':!scripts/break-checks.py'); then
  echo "These still name what is gone:" >&2
  printf '%s\n' "$left" >&2
fi
if left=$(git grep -nE 'ratatui|crossterm|merman|pulldown-latex|\.rs\b' -- docs/ARCHITECTURE.md docs/DEVELOPMENT.md CONTRIBUTING.md README.md); then
  echo "These describe the Rust version still; put them right by the Blood one:" >&2
  printf '%s\n' "$left" | cut -c1-160 >&2
fi
echo "Staged. Nothing is committed."

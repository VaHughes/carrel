#!/usr/bin/env bash
# Runs blood check, test and lint over Carrel, and the tests that drive the
# finished terminal reader, which it builds first. The gate, here and in CI.
#
#   test.sh [--desktop]    with the three packages that need GTK and WebKitGTK
#   test.sh --program      only the tests that drive the program
#
# CARREL_PROGRAM=FILE tests that program instead of building one.
#
# Reads CARREL_PACKAGES as build.sh does. Lint may say one thing as a warning:
# sleep_in_test, twice, for two tests in state/ that wait for a lock on purpose.
set -euo pipefail
. "$(dirname "$0")/lib.sh"
case ${1:-} in '' | --desktop | --program) ;; *) die "unknown option $1" ;; esac
case ${CARREL_PROGRAM:-} in '' | /*) ;; *) die "CARREL_PROGRAM is to be a whole path" ;; esac
ready_blood
work=$(mktemp -d)
trap 'rm -rf "$work"; [ -z "${CARREL_PACKAGES:-}" ] || rm -rf "$BLOOD_PKG_CACHE"' EXIT

if [ "${1:-}" != --desktop ]; then
  # Naming packages to `blood test` also runs what depends on them, GTK and all,
  # so the three are left out of a copy of the workspace.
  cp -R blood "$work/"
  rm -rf "$work/blood/release" "$work/blood/gtk" "$work/blood/carrel_gtk" "$work/blood/page"
  sed 's/, "gtk"//; s/, "carrel_gtk"//; s/, "page"//' blood/workspace.blood >"$work/blood/workspace.blood"
  ! grep gtk "$work/blood/workspace.blood" >/dev/null || die "blood/workspace.blood has changed its shape"
  cd "$work/blood"
else
  cd blood
fi

# Blood gives a test 30 seconds. A few properties need more on a loaded or slow
# machine, as the builders of the distributions are.
export BLOOD_TEST_TIMEOUT_MS=${BLOOD_TEST_TIMEOUT_MS:-300000}

# run_tests LEAST ARGUMENT...: `blood test`, which has to find so many.
run_tests() {
  local least=$1 status=0 ran
  shift
  blood test --frozen "$@" >"$work/tests" 2>&1 || status=$?
  grep -vE '^  pass|^$| \(depth [0-9]+, [A-Za-z]+\) native$' "$work/tests" || true
  if [ "$status" -ne 0 ]; then
    grep -B1 '^  fail' "$work/tests" | grep ' native$' || true
    die "blood test failed"
  fi
  # A run that found nothing to run is not a pass.
  ran=$(sed -n 's/.*picked=\([0-9]*\).*/\1/p' "$work/tests" | tail -1)
  [ "${ran:-0}" -ge "$least" ] || die "only ${ran:-0} tests were found"
}

if [ "${1:-}" != --program ]; then
  echo "== blood check"
  blood check --frozen
  echo "== blood test"
  run_tests 1000 --skip-tag program
fi

echo "== the program, from outside"
if [ -z "${CARREL_PROGRAM:-}" ]; then
  "$here/build.sh" -o "$work/carrel"
  export CARREL_PROGRAM=$work/carrel
fi
# Blood keeps the verdict of a test whose code has not changed, and it does not
# know of the program.
BLOOD_NO_VERDICT_CACHE=1 run_tests 60 --tag program
[ "${1:-}" != --program ] || { echo "All passed."; exit 0; }

echo "== blood lint"
status=0
said=$(blood lint --frozen 2>&1) || status=$?
printf '%s\n' "$said"
[ "$status" -le 1 ] || die "blood lint did not run"
known='warning lint\[sleep_in_test\] \(carrel_state\.'
# With --all-errors or not, a finding is `FILE:LINE:COLUMN: KIND ...`.
others=$(printf '%s\n' "$said" | grep -E '^[^ ]+:[0-9]+:[0-9]+: ' | grep -vE ": (advice|$known)" || true)
count=$(printf '%s\n' "$said" | grep -cE "$known" || true)
[ -z "$others" ] || die "blood lint has something new to say: $others"
[ "$count" -le 2 ] || die "$count tests of carrel_state sleep, where two may"
[ "$status" -eq 0 ] || [ "$count" -gt 0 ] || die "blood lint failed without a finding this script knows"
echo "All passed."

# shellcheck shell=bash
# The runner of the script tests, sourced by every scripts/tests/*.test.sh. A test is a function
# whose name reads `outcome_when_condition`; the file ends with `run_tests <name>...`, which runs
# each one in a subshell of its own under `set -euo pipefail`, prints `ok <name>` or
# `FAIL <name>: <why>`, and returns 1 when any failed. Bash 3.2 (macOS) and later.
#   fail <why>          ends the running test as failed
#   ok <cmd>...         runs a command that must exit 0
#   exits <n> <cmd>...  runs a command that must exit <n>
#   tmpdir              prints a new empty directory, removed when the test ends
# `ok` and `exits` leave the command's stdout in "$out" and its stderr in "$err".
set -euo pipefail
export LC_ALL=C

# The running test's directory, and the files `ok` and `exits` write; set by run_tests.
test_dir="" out="" err=""

fail() {
  printf '%s\n' "$*" > "$test_dir/why"
  exit 1
}

ok() {
  local status=0
  "$@" > "$out" 2> "$err" || status=$?
  [ "$status" -eq 0 ] || fail "$* exited $status: $(tr '\n' ' ' < "$err")"
}

exits() {
  local want="$1" status=0
  shift
  "$@" > "$out" 2> "$err" || status=$?
  [ "$status" -eq "$want" ] || fail "$* exited $status, not $want: $(tr '\n' ' ' < "$err")"
}

tmpdir() {
  mktemp -d "$test_dir/tmp.XXXXXX"
}

run_tests() {
  local name status why failed=0 root
  root="$(mktemp -d "${TMPDIR:-/tmp}/droidless-tests.XXXXXX")"
  # shellcheck disable=SC2064 # root is fixed now, and must be removed however the file ends.
  trap "rm -rf '$root'" EXIT
  for name in "$@"; do
    case "$name" in
      *_when_*) ;;
      *) echo "FAIL $name: the name does not read outcome_when_condition"; failed=1; continue ;;
    esac
    test_dir="$root/$name" out="$root/$name/out" err="$root/$name/err"
    mkdir "$test_dir"
    # Not `|| status=$?`: a subshell on the left of `||` runs with errexit off, set -e or not.
    set +e
    ( set -euo pipefail; "$name" ) > "$test_dir/log" 2>&1
    status=$?
    set -e
    if [ "$status" -eq 0 ]; then
      echo "ok $name"
      continue
    fi
    failed=1
    if [ -s "$test_dir/why" ]; then
      why="$(cat "$test_dir/why")"
    else
      why="a command failed (exit $status): $(tail -n 3 "$test_dir/log" | tr '\n' ' ')"
    fi
    echo "FAIL $name: $why"
  done
  return "$failed"
}

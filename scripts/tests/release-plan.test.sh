#!/usr/bin/env bash
# scripts/release-plan.sh in a throwaway git repository, with a stub gh and git-cliff on PATH, so
# nothing reaches GitHub: when the nightly releases, when it only builds, and what it refuses
# (M10 D2, D3).
#   bash scripts/tests/release-plan.test.sh
# shellcheck disable=SC2329 # the tests are called by name, through run_tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=scripts/tests/lib.sh
. "$here/lib.sh"
plan="$(cd "$here/.." && pwd)/release-plan.sh"
# The repositories are made and read without the machine's git configuration (signing, hooks).
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com

# repo: makes a repository with one commit, `chore: start`, and prints its directory.
repo() {
  local d
  d="$(tmpdir)"
  git -C "$d" init -q -b main
  commit "$d" 'chore: start'
  printf '%s\n' "$d"
}

# commit <repo> <subject>
commit() {
  git -C "$1" commit -q --allow-empty -m "$2"
}

# stubs: a directory holding a gh and a git-cliff that log their arguments to <dir>/calls.
#   gh release view <tag> answers as GitHub does when <tag> is a line of <dir>/releases, and fails
#   `release not found` otherwise; gh api prints <dir>/ci (default 1), the count of ci.yml's passed
#   runs; git-cliff prints <dir>/bumped.
stubs() {
  local d
  d="$(tmpdir)"
  : > "$d/releases"
  echo 1 > "$d/ci"
  : > "$d/bumped"
  # shellcheck disable=SC2016 # the stubs expand their own arguments.
  printf '#!/bin/sh
echo "gh $*" >> "%s/calls"
case "$1 $2" in
  "release view")
    if grep -qx "$3" "%s/releases"; then echo "$3"; exit 0; fi
    echo "release not found" >&2; exit 1 ;;
  "api "*) cat "%s/ci" ;;
  *) echo "gh stub: $*" >&2; exit 3 ;;
esac
' "$d" "$d" "$d" > "$d/gh"
  # shellcheck disable=SC2016
  printf '#!/bin/sh\necho "git-cliff $*" >> "%s/calls"\ncat "%s/bumped"\n' "$d" "$d" > "$d/git-cliff"
  chmod +x "$d/gh" "$d/git-cliff"
  printf '%s\n' "$d"
}

# run_plan <stubs> <event> <first_version> <publish>: the plan, in the current directory.
run_plan() {
  env PATH="$1:$PATH" EVENT="$2" FIRST_VERSION="$3" PUBLISH="$4" GH_REPO=owner/droidless bash "$plan"
}

# A repository whose v0.1.0 has its release, then a `feat: x`; the stubs say git-cliff proposes
# v0.2.0 and ci.yml passed. Sets `r` and `s`, and enters the repository.
released() {
  r="$(repo)"
  git -C "$r" tag v0.1.0
  commit "$r" 'feat: x'
  s="$(stubs)"
  echo v0.1.0 > "$s/releases"
  echo v0.2.0 > "$s/bumped"
  cd "$r"
}

# want <file> <text>: the file holds exactly the text.
want() {
  [ "$(cat "$1")" = "$2" ] || fail "$1 holds [$(cat "$1")], not [$2]"
}

plan_is_empty_when_no_tag_exists_on_a_schedule() {
  # Arrange
  local r s
  r="$(repo)"
  commit "$r" 'feat: x'
  s="$(stubs)"
  cd "$r"
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  want "$out" "version=
sha=$(git rev-parse HEAD)
publish=false"
  [ ! -e "$s/calls" ] || fail "it asked: $(cat "$s/calls")"
}

plan_is_empty_when_dispatched_without_a_first_version_and_no_tag() {
  # Arrange
  local r s
  r="$(repo)"
  commit "$r" 'feat: x'
  s="$(stubs)"
  cd "$r"
  # Act
  ok run_plan "$s" workflow_dispatch '' true
  # Assert
  want "$out" "version=
sha=$(git rev-parse HEAD)
publish=false"
  want "$err" "::notice::no v* tag: the first release is dispatched with first_version"
}

plan_takes_the_first_version_when_dispatched_with_one_and_no_tag() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  # Act
  ok run_plan "$s" workflow_dispatch 0.1.0 true
  # Assert
  want "$out" "version=0.1.0
sha=$(git rev-parse HEAD)
publish=true"
  [ "$(wc -l < "$out" | tr -d ' ')" = 3 ] || fail "it printed $(wc -l < "$out") lines"
  ! grep -q git-cliff "$s/calls" || fail "git-cliff was asked: $(cat "$s/calls")"
  grep -qx "gh api repos/owner/droidless/actions/workflows/ci.yml/runs?head_sha=$(git rev-parse HEAD)&event=push&status=success --jq .total_count" "$s/calls" \
    || fail "ci.yml's runs were not asked: $(cat "$s/calls")"
}

plan_publishes_nothing_when_dispatched_without_publish() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  # Act
  ok run_plan "$s" workflow_dispatch 0.1.0 false
  # Assert
  want "$out" "version=0.1.0
sha=$(git rev-parse HEAD)
publish=false"
}

plan_publishes_nothing_when_dispatched_with_an_empty_publish() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  # Act
  ok run_plan "$s" workflow_dispatch 0.1.0 ''
  # Assert
  grep -qx 'version=0.1.0' "$out" || fail "it printed: $(cat "$out")"
  grep -qx 'publish=false' "$out" || fail "it printed: $(cat "$out")"
}

plan_publishes_when_dispatched_with_publish_true() {
  # Arrange
  local r s
  released
  # Act
  ok run_plan "$s" workflow_dispatch '' true
  # Assert
  want "$out" "version=0.2.0
sha=$(git rev-parse HEAD)
publish=true"
}

plan_publishes_when_a_schedule_finds_a_due_version() {
  # Arrange
  local r s
  released
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  want "$out" "version=0.2.0
sha=$(git rev-parse HEAD)
publish=true"
  grep -qx 'gh release view v0.1.0 --json tagName --jq .tagName' "$s/calls" || fail "the release was not asked: $(cat "$s/calls")"
  grep -qx 'git-cliff --bumped-version' "$s/calls" || fail "git-cliff was not asked: $(cat "$s/calls")"
}

plan_refuses_the_first_version_when_it_is_one_point_zero() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  # Act
  exits 1 run_plan "$s" workflow_dispatch 1.0.0 true
  # Assert
  want "$err" "release-plan: first_version 1.0.0 is not 0.x.y"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_refuses_a_first_version_when_a_tag_exists() {
  # Arrange
  local r s
  released
  # Act
  exits 1 run_plan "$s" workflow_dispatch 0.3.0 true
  # Assert
  want "$err" "release-plan: first_version is for the first release only; v0.1.0 exists"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_refuses_when_the_latest_tag_has_no_release() {
  # Arrange
  local r s
  released
  git tag v0.1.1
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" 'release-plan: the tag v0.1.1 has no GitHub release: it was not made by nightly.yml — disable the "release tags" ruleset, delete the tag, enable the ruleset'
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_refuses_when_the_release_cannot_be_looked_up() {
  # Arrange
  local r s
  released
  printf '#!/bin/sh\necho "HTTP 401: Bad credentials" >&2\nexit 1\n' > "$s/gh"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: cannot look up the release of v0.1.0: HTTP 401: Bad credentials"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_is_empty_when_only_docs_commits_follow_the_tag() {
  # Arrange
  local r s
  r="$(repo)"
  git -C "$r" tag v0.1.0
  commit "$r" 'docs: say more'
  commit "$r" 'chore(deps): bump'
  s="$(stubs)"
  echo v0.1.0 > "$s/releases"
  cd "$r"
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  want "$out" "version=
sha=$(git rev-parse HEAD)
publish=false"
  ! grep -q git-cliff "$s/calls" || fail "git-cliff was asked: $(cat "$s/calls")"
}

plan_counts_a_breaking_change_when_its_type_is_not_releasable() {
  # Arrange
  local r s
  released
  git reset -q --hard v0.1.0
  commit . 'refactor!: drop the old flag'
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  grep -qx 'version=0.2.0' "$out" || fail "it printed: $(cat "$out")"
}

plan_refuses_when_git_cliff_proposes_one_point_zero() {
  # Arrange
  local r s
  released
  echo v1.0.0 > "$s/bumped"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: git-cliff proposes 1.0.0; droidless stays 0.x until every milestone is accepted"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

# A released v0.2.0 on main, then a v0.1.5 above it on a newer commit, then `fix: y`: git-cliff
# bumps from the nearest tag, v0.1.5, and proposes v0.1.6.
lower_tag_above() {
  released
  git tag v0.2.0
  commit . 'chore: tidy'
  git tag v0.1.5
  commit . 'fix: y'
  echo v0.2.0 >> "$s/releases"
  echo v0.1.6 > "$s/bumped"
}

plan_refuses_when_git_cliff_proposes_a_version_below_the_latest_tag() {
  # Arrange
  local r s
  lower_tag_above
  echo v0.1.5 >> "$s/releases"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: git-cliff proposes 0.1.6, which is not above v0.2.0: a v* tag was pushed by hand"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_refuses_when_the_nearest_tag_has_no_release() {
  # Arrange
  local r s
  lower_tag_above
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" 'release-plan: the tag v0.1.5 has no GitHub release: it was not made by nightly.yml — disable the "release tags" ruleset, delete the tag, enable the ruleset'
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
  ! grep -q git-cliff "$s/calls" || fail "git-cliff was asked: $(cat "$s/calls")"
}

plan_refuses_when_git_cliff_proposes_no_version() {
  # Arrange
  local r s
  released
  echo 'something else' > "$s/bumped"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: git-cliff proposes 'something else', which is no x.y.z"
}

plan_is_empty_when_git_cliff_proposes_the_latest_tag() {
  # Arrange
  local r s
  released
  echo v0.1.0 > "$s/bumped"
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  grep -qx 'version=' "$out" || fail "it printed: $(cat "$out")"
  grep -qx 'publish=false' "$out" || fail "it printed: $(cat "$out")"
}

plan_refuses_when_the_next_tag_exists_elsewhere() {
  # Arrange
  local r s
  released
  git checkout -q -b side v0.1.0
  commit . 'fix: elsewhere'
  git tag v0.2.0
  git checkout -q main
  echo v0.2.0 >> "$s/releases"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: the tag v0.2.0 exists already, on another commit than $(git rev-parse HEAD); gh release create would release that tag"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_refuses_the_first_version_when_its_tag_exists_elsewhere() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  git checkout -q -b side
  commit . 'feat: elsewhere'
  git tag v0.1.0
  git checkout -q main
  # Act
  exits 1 run_plan "$s" workflow_dispatch 0.1.0 true
  # Assert
  want "$err" "release-plan: the tag v0.1.0 exists already, on another commit than $(git rev-parse HEAD); gh release create would release that tag"
}

plan_is_empty_with_a_warning_on_a_schedule_when_ci_has_not_passed() {
  # Arrange
  local r s
  released
  echo 0 > "$s/ci"
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  want "$out" "version=
sha=$(git rev-parse HEAD)
publish=false"
  want "$err" "::warning::not releasing v0.2.0: ci.yml has not passed on $(git rev-parse HEAD)"
}

plan_fails_on_a_dispatch_when_ci_has_not_passed() {
  # Arrange
  local r s
  released
  echo 0 > "$s/ci"
  # Act
  exits 1 run_plan "$s" workflow_dispatch '' true
  # Assert
  want "$err" "release-plan: ci.yml has not passed on $(git rev-parse HEAD)"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_fails_when_the_ci_count_is_not_a_number() {
  # Arrange
  local r s
  released
  echo 'null' > "$s/ci"
  # Act
  exits 1 run_plan "$s" schedule '' ''
  # Assert
  want "$err" "release-plan: gh api answered 'null' for ci.yml's passed runs on $(git rev-parse HEAD)"
}

plan_refuses_when_the_tags_cannot_be_listed() {
  # Arrange
  local r s
  released
  # A git that fails `git tag` as a broken repository would, and is the real git otherwise.
  # shellcheck disable=SC2016 # the stub expands its own arguments.
  printf '#!/bin/sh\nif [ "$1" = tag ]; then echo "fatal: bad object" >&2; exit 128; fi\nexec "%s" "$@"\n' \
    "$(command -v git)" > "$s/git"
  chmod +x "$s/git"
  # Act
  exits 1 run_plan "$s" workflow_dispatch 0.3.0 true
  # Assert
  want "$err" "release-plan: cannot list the v* tags: fatal: bad object"
  [ ! -s "$out" ] || fail "it printed: $(cat "$out")"
}

plan_finds_the_releasable_commit_when_the_log_is_longer_than_a_pipe_holds() {
  # Arrange
  local r s i msg
  released
  # 3000 commits of about 120 bytes after v0.1.0, far more than a pipe holds, then `feat: newest`,
  # the first subject git log prints.
  {
    printf 'commit refs/heads/main\ncommitter t <t@example.com> 0 +0000\ndata 6\nchore\n\nfrom %s\n\n' \
      "$(git rev-parse HEAD)"
    i=0
    while [ "$i" -lt 3000 ]; do
      msg="chore: tidy $i $(printf '%0100d' 0)"
      printf 'commit refs/heads/main\ncommitter t <t@example.com> 0 +0000\ndata %d\n%s\n\n' "${#msg}" "$msg"
      i=$((i + 1))
    done
  } | git fast-import --quiet
  git reset -q --hard main
  commit . 'feat: newest'
  # Act
  ok run_plan "$s" schedule '' ''
  # Assert
  grep -qx 'version=0.2.0' "$out" || fail "it printed: $(cat "$out") $(cat "$err")"
}

plan_is_exit_2_when_the_inputs_are_not_known() {
  # Arrange
  local r s
  r="$(repo)"
  s="$(stubs)"
  cd "$r"
  # Act
  exits 2 run_plan "$s" push '' ''
  exits 2 run_plan "$s" schedule '' yes
  exits 2 env PATH="$s:$PATH" EVENT=schedule bash "$plan"
  # Assert
  [ ! -e "$s/calls" ] || fail "it asked: $(cat "$s/calls")"
}

run_tests \
  plan_is_empty_when_no_tag_exists_on_a_schedule \
  plan_is_empty_when_dispatched_without_a_first_version_and_no_tag \
  plan_takes_the_first_version_when_dispatched_with_one_and_no_tag \
  plan_publishes_nothing_when_dispatched_without_publish \
  plan_publishes_nothing_when_dispatched_with_an_empty_publish \
  plan_publishes_when_dispatched_with_publish_true \
  plan_publishes_when_a_schedule_finds_a_due_version \
  plan_refuses_the_first_version_when_it_is_one_point_zero \
  plan_refuses_a_first_version_when_a_tag_exists \
  plan_refuses_when_the_latest_tag_has_no_release \
  plan_refuses_when_the_release_cannot_be_looked_up \
  plan_is_empty_when_only_docs_commits_follow_the_tag \
  plan_counts_a_breaking_change_when_its_type_is_not_releasable \
  plan_refuses_when_git_cliff_proposes_one_point_zero \
  plan_refuses_when_git_cliff_proposes_a_version_below_the_latest_tag \
  plan_refuses_when_the_nearest_tag_has_no_release \
  plan_refuses_when_git_cliff_proposes_no_version \
  plan_is_empty_when_git_cliff_proposes_the_latest_tag \
  plan_refuses_when_the_next_tag_exists_elsewhere \
  plan_refuses_the_first_version_when_its_tag_exists_elsewhere \
  plan_is_empty_with_a_warning_on_a_schedule_when_ci_has_not_passed \
  plan_fails_on_a_dispatch_when_ci_has_not_passed \
  plan_fails_when_the_ci_count_is_not_a_number \
  plan_refuses_when_the_tags_cannot_be_listed \
  plan_finds_the_releasable_commit_when_the_log_is_longer_than_a_pipe_holds \
  plan_is_exit_2_when_the_inputs_are_not_known

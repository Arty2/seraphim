#!/usr/bin/env bash
# What a CI run has to do: the same files are checked once and built once
# (.github/workflows/ci.yml, job `plan`). Writes `check=` and `build=` (true or false) to
# $GITHUB_OUTPUT and why to the run's summary. Fails, stopping the run, for a pre-release
# from a branch that's behind main.
#
# From the workflow: REPO (owner/name), SHA (the commit; a pull request's own, not its
# merge), EVENT, ACTION (a pull request's), DRAFT, LABELLED (has the `build` label),
# RELEASE_TAG, RUN_ID, WORKFLOW (the workflow's file name), and GH_TOKEN for `gh`.
#
# When GitHub can't be asked, the checks run: only a pass that was found skips them.
set -euo pipefail

# The jobs' names in ci.yml, up to where they vary.
CHECK_JOB='Check ('
BUILD_JOB='Build x64'
# Between looks at a run that may still pass, and how many: longer than a whole run takes.
LOOK_SECS=${LOOK_SECS:-20}
LOOKS=${LOOKS:-120}

say() { echo "$1"; echo "- $1" >> "${GITHUB_STEP_SUMMARY:-/dev/null}"; }
finish() {
  { echo "check=$1"; echo "build=$2"; } >> "${GITHUB_OUTPUT:-/dev/stdout}"
  exit 0
}

# How many of `$1`'s commits `$2` lacks. Fails when GitHub doesn't say.
behind() { gh api "repos/$REPO/compare/$1...$2?per_page=1" --jq .behind_by; }

# How many jobs named `$2`… passed on commit `$1`.
passes() {
  gh api "repos/$REPO/commits/$1/check-runs?filter=all&per_page=100" |
    jq --arg name "$2" '[.check_runs[] | select(.app.slug == "github-actions"
      and .conclusion == "success" and (.name | startswith($name)))] | length'
}

# How many earlier runs of this workflow on commit `$1` haven't ended. Only earlier ones:
# two runs never wait for each other.
running() {
  gh api "repos/$REPO/actions/runs?head_sha=$1&per_page=100" |
    jq --argjson me "$RUN_ID" --arg file "/$WORKFLOW" '[.workflow_runs[]
      | select(.id < $me and .status != "completed" and (.path | endswith($file)))] | length'
}

# Whether a job named `$1`… passed on one of the commits after it, waiting for an earlier
# run that may still do it.
passed() {
  local name=$1 look sha n busy
  shift
  for ((look = 0; look < LOOKS; look++)); do
    # Before the passes: a run that ends between the two has its pass seen.
    busy=0
    for sha in "$@"; do
      n=$(running "$sha") || return 1
      busy=$((busy + n))
    done
    for sha in "$@"; do
      n=$(passes "$sha" "$name") || return 1
      if ((n > 0)); then
        say "\`$name…\` passed already on ${sha:0:7}, the same files."
        return 0
      fi
    done
    ((busy > 0)) || return 1
    echo "waiting for an earlier run on the same files"
    sleep "$LOOK_SECS"
  done
  return 1
}

# The commits with exactly these files: this one and, for a merge that changed nothing over
# the branch it merged, that branch's.
same_files() {
  echo "$SHA"
  local parents first second mine theirs missing
  parents=$(gh api "repos/$REPO/commits/$SHA" \
    --jq '[.parents[].sha] | if length == 2 then join(" ") else "" end') || return 0
  [[ -n $parents ]] || return 0
  read -r first second <<< "$parents"
  mine=$(gh api "repos/$REPO/commits/$SHA" --jq .commit.tree.sha) || return 0
  theirs=$(gh api "repos/$REPO/commits/$second" --jq .commit.tree.sha) || return 0
  missing=$(behind "$first" "$second") || return 0
  if [[ $mine == "$theirs" && $missing == 0 ]]; then echo "$second"; fi
}

prerelease=false
case "$RELEASE_TAG" in
  '') ;;
  *-*) prerelease=true ;;
  *)
    say "A stable release: everything runs."
    finish true true
    ;;
esac

# A pull request's checks run on it merged with main as it was then. With all of today's
# main in the commit, that was these very files; behind main, a pass says less.
missing=$(behind main "$SHA") || missing=unknown
if $prerelease && [[ $missing != 0 ]]; then
  echo "::error::$RELEASE_TAG: this branch must have all of main in it (commits missing: $missing). Merge main into it first."
  exit 1
fi

mapfile -t commits < <(same_files)

build=false
if [[ $EVENT == workflow_dispatch || -n $RELEASE_TAG || $LABELLED == true ]]; then
  build=true
elif [[ $EVENT == pull_request && ($ACTION == ready_for_review || ($ACTION == opened && $DRAFT == false)) ]]; then
  if passed "$BUILD_JOB" "${commits[@]}"; then
    say "Built already: nothing to do."
    finish false false
  fi
  build=true
fi

if [[ $missing == 0 ]] && passed "$CHECK_JOB" "${commits[@]}"; then
  finish false "$build"
fi
say "The checks run: no pass was found for these files."
finish true "$build"

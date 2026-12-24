#!/usr/bin/env bash
# Tests scripts/ci-plan.sh with a stand-in for `gh`. Needs bash and jq.
set -uo pipefail
cd "$(dirname "$0")" || exit 1
dir=$(mktemp -d) || exit 1
trap 'rm -rf "${dir:?}"' EXIT
failed=0

# `gh api <path> [--jq <filter>]`: answers from a file named for the path; one ending in
# `.next` takes its place after the first look.
cat > "$dir/gh" <<'GH'
#!/usr/bin/env bash
path=${2#repos/o/r/}
file="$FIXTURES/$(tr / _ <<< "${path%%\?*}")"
if [[ $path == *head_sha=* ]]; then sha=${path#*head_sha=}; file="$FIXTURES/runs_${sha%%&*}"; fi
if [[ ! -f $file ]]; then
  case "$file" in
    *_check-runs) echo '{"check_runs":[]}' ;;
    */runs_*) echo '{"workflow_runs":[]}' ;;
    *) echo "no answer for $2" >&2; exit 1 ;;
  esac
  exit
fi
if [[ ${3:-} == --jq ]]; then jq -r "$4" "$file"; else cat "$file"; fi
if [[ -f $file.next ]]; then mv "$file.next" "$file"; fi
GH
chmod +x "$dir/gh"

# A GitHub that knows nothing; and one with commit `c`, not behind main.
empty() { FIXTURES=$(mktemp -d "$dir/XXXXXX") || exit 1; export FIXTURES; }
new() { empty; commit c t p1; behind_by main c 0; }
commit() { # sha tree parents…
  local sha=$1 tree=$2
  shift 2
  jq -n --arg t "$tree" '{commit: {tree: {sha: $t}}, parents: [$ARGS.positional[] | {sha: .}]}' \
    --args "$@" > "$FIXTURES/commits_$sha"
}
behind_by() { echo "{\"behind_by\": $3}" > "$FIXTURES/compare_$1...$2"; }
job() { # sha name conclusion [suffix]
  jq -n --arg n "$2" --arg c "$3" \
    '{check_runs: [{name: $n, conclusion: $c, app: {slug: "github-actions"}}]}' \
    > "$FIXTURES/commits_$1_check-runs${4:-}"
}
run() { # sha id: one that hasn't ended
  jq -n --argjson i "$2" \
    '{workflow_runs: [{id: $i, status: "in_progress", path: ".github/workflows/ci.yml"}]}' \
    > "$FIXTURES/runs_$1"
}
# expect <what> <"check build", or refused> [VAR=value…]
expect() {
  local what=$1 want=$2 got
  shift 2
  : > "$dir/out"
  if env PATH="$dir:$PATH" REPO=o/r SHA=c EVENT=pull_request ACTION=synchronize DRAFT=true \
    LABELLED=false RELEASE_TAG= RUN_ID=100 WORKFLOW=ci.yml LOOK_SECS=0 LOOKS=5 \
    GITHUB_OUTPUT="$dir/out" GITHUB_STEP_SUMMARY=/dev/null "$@" \
    bash ./ci-plan.sh > "$dir/log" 2>&1; then
    got=$(sed 's/.*=//' "$dir/out" | paste -sd' ' -)
  else
    got=refused
  fi
  if [[ $got == "$want" ]]; then
    echo "ok    $what"
  else
    echo "FAIL  $what: wanted '$want', got '$got'"
    sed 's/^/      /' "$dir/log"
    failed=1
  fi
}
C='Check (gates)'
B='Build x64'
beta=(EVENT=workflow_dispatch ACTION= DRAFT= RELEASE_TAG=v1.0.0-beta)
main=(EVENT=push ACTION= DRAFT=)
ready=(ACTION=ready_for_review DRAFT=false)

new; expect 'a push to a draft is checked, not built' 'true false'
new; expect 'a push to a labelled one is built too' 'true true' LABELLED=true
new; job c "$C" success
expect 'a beta takes the pass its commit has' 'false true' "${beta[@]}"
new; job c "$C" failure
expect 'a beta after a failure is checked' 'true true' "${beta[@]}"
new; job c "$C" skipped
expect 'a skipped check is no pass' 'true true' "${beta[@]}"
new; job c "$C" success; behind_by main c 2
expect 'a beta behind main is refused' refused "${beta[@]}"
empty; commit c t p1
expect "a beta is refused when that can't be told" refused "${beta[@]}"
new; job c "$C" success
expect 'a stable release is always checked' 'true true' "${beta[@]}" RELEASE_TAG=v1.0.0
new; run c 90; job c "$C" failure; job c "$C" success .next
expect 'a beta waits for the check that is running' 'false true' "${beta[@]}"
new; run c 110
expect 'nobody waits for a later run' 'true true' "${beta[@]}"
new; run c 90
expect 'waiting ends' 'true true' "${beta[@]}"
new; job c "$B" success
expect 'marked ready with a build: nothing' 'false false' "${ready[@]}"
new; job c "$B" success; behind_by main c 2
expect 'marked ready with a build, behind main: nothing' 'false false' "${ready[@]}"
new; job c "$C" success
expect 'marked ready without a build: built' 'false true' "${ready[@]}"
new; job c "$C" success; behind_by main c 2
expect 'marked ready without one, behind main: checked too' 'true true' "${ready[@]}"
new; commit c t p1 p2; commit p2 t; behind_by p1 p2 0; job p2 "$C" success
expect 'a merge that changed nothing: nothing' 'false false' "${main[@]}"
new; commit c t p1 p2; commit p2 other; behind_by p1 p2 1; job p2 "$C" success
expect 'a merge with other work on main is checked' 'true false' "${main[@]}"
new; expect 'a direct push to main is checked' 'true false' "${main[@]}"
empty; expect "when GitHub doesn't answer: checked" 'true false' "${main[@]}"
exit $failed

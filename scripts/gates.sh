#!/usr/bin/env bash
# The project's rules that no compiler or linter checks (AGENTS.md), run first in CI's
# Check job and by hand: `bash scripts/gates.sh`. Seconds, no build, no network.
#
# Each check prints `ok` or `FAIL` with what to do. A check that can't read what it
# checks fails: a rule that silently passes when its input is missing protects nothing.
# Every limit can be set from the environment, so a failure can be tried without editing
# anything: `CHANGELOG_MAX=1 bash scripts/gates.sh`, `CHANGELOG=other.md bash …`.
set -uo pipefail
# Files may come with CRLF line ends (Git on Windows), so each read strips \r first.

cd "$(dirname "$0")/.."

CHANGELOG="${CHANGELOG:-CHANGELOG.md}"
# Lines (bullets) per release in CHANGELOG.md. Each release's section starts its notes
# on GitHub; past this, it stops being readable there (AGENTS.md, Work).
CHANGELOG_MAX="${CHANGELOG_MAX:-15}"
# Lines in AGENTS.md, read in full by every session: a long instructions file trains
# whoever reads it to skim. Raise it in the commit that earns it, saying why.
AGENTS_MAX="${AGENTS_MAX:-140}"

failed=0
ok() { printf 'ok    %s\n' "$1"; }
fail() { printf 'FAIL  %s\n' "$1"; failed=1; }
need() { [ -r "$1" ] || { fail "can't read $1"; return 1; }; }

# --- One version everywhere ------------------------------------------------------------
# AGENTS.md, Work: the root Cargo.toml's version, its two workspace dependency lines,
# Cargo.lock's own crates and the top CHANGELOG.md heading all move together.
if need Cargo.toml && need Cargo.lock && need "$CHANGELOG"; then
  version=$(tr -d '\r' < Cargo.toml | awk '/^\[workspace.package\]/{p=1;next} /^\[/{p=0} p && /^version *=/{gsub(/[" ]/,"",$0); sub(/version=/,""); print; exit}')
  if [ -z "$version" ]; then
    fail "no version in Cargo.toml's [workspace.package]"
  else
    bad=$(grep -E '^seraphim-(core|win|remote) *= *\{' Cargo.toml | grep -v "version = \"$version\"")
    [ -z "$bad" ] && ok "workspace dependencies are $version" \
      || fail "Cargo.toml's workspace dependency lines aren't version $version: $bad"
    lock=$(tr -d '\r' < Cargo.lock | awk '/^name = "seraphim-/{n=$3; getline; gsub(/"/,"",$3); print n"="$3}' | grep -v "=$version\$")
    [ -z "$lock" ] && ok "Cargo.lock's crates are $version" \
      || fail "Cargo.lock disagrees ($lock): run cargo update -w"
    top=$(tr -d '\r' < "$CHANGELOG" | grep -m1 -E '^## ' | sed -E 's/^## v([^ ]+).*/\1/')
    [ "$top" = "$version" ] && ok "$CHANGELOG starts at v$version" \
      || fail "$CHANGELOG's top heading is v$top, Cargo.toml says $version: rename the top heading (## v$version · unreleased)"
  fi
fi

# --- The changelog the releases show ---------------------------------------------------
# CI finds a release's section by its `## v… · …` heading and puts it in the notes; versions
# before 0.6.0 also show it in the app, which reads `### …` and `- …` lines and nothing else.
if need "$CHANGELOG"; then
  out=$(tr -d '\r' < "$CHANGELOG" | awk -v max="$CHANGELOG_MAX" '
    /^## / {
      if ($0 !~ /^## v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)? · (unreleased|[0-9]{4}-[0-9]{2}-[0-9]{2})$/ &&
          $0 !~ /^## v[0-9]+\.[0-9]+\.[0-9]+$/) { print "heading not in the app'"'"'s shape: " $0; bad=1 }
      rel=$2; n[rel]=0; order[++k]=rel; next
    }
    /^### / { if (rel && $0 != "### New" && $0 != "### Fixed") { print rel ": section should be New or Fixed: " $0; bad=1 }; next }
    /^- / && rel {
      n[rel]++
      if ($0 ~ /\*\*|\]\(|__/) { print rel ": bold or a link (the app shows plain text): " substr($0, 1, 60); bad=1 }
    }
    END {
      for (i = 1; i <= k; i++) if (n[order[i]] > max) { print order[i] ": " n[order[i]] " lines, the limit is " max " (group related changes)"; bad=1 }
      exit bad
    }' 2>&1)
  if [ $? -eq 0 ]; then ok "$CHANGELOG: each release in shape and at most $CHANGELOG_MAX lines"
  else while IFS= read -r line; do fail "$CHANGELOG: $line"; done <<< "$out"; fi
fi

# --- Rust rules clippy doesn't enforce -------------------------------------------------
# AGENTS.md, Rust style: overrides are #[expect(lint, reason = "…")], never #[allow].
# Generated code may #[allow] (an #[expect] there breaks when the generator changes):
# build scripts' output, and attributes whose reason says the code is generated.
allows=$(grep -rn --include='*.rs' -E -A4 '#!?\[allow\(' crates | grep -v '/build\.rs[:-]' | awk '
  /#!?\[allow\(/ { if (site && !gen) print site; site=$0; gen=0 }
  /reason *= *".*generat/ { gen=1 }
  END { if (site && !gen) print site }')
[ -z "$allows" ] && ok "no #[allow] but for generated code" \
  || fail "use #[expect(lint, reason = \"…\")] instead of #[allow]:
$allows"

# Unsafe lives only in seraphim-win, behind safe functions.
unsafe=$(grep -rn --include='*.rs' -E '(^|[^_[:alnum:]])unsafe *(\{|fn|impl|extern)' \
  crates/seraphim-core crates/seraphim-remote crates/seraphim-app crates/seraphim-cli | grep -vE ':[[:space:]]*//')
[ -z "$unsafe" ] && ok "unsafe only in seraphim-win" \
  || fail "unsafe outside seraphim-win:
$unsafe"

# Menus size themselves (widgets::fit_menu, or a width of their own): egui lays an
# unsized menu out at its default area width, far wider than its rows.
menus=$(grep -rn --include='*.rs' -A8 -E 'Popup::(menu|context_menu)\(' crates/seraphim-app/src \
  | grep -v '/widgets\.rs[:-]' | awk '
  /Popup::(menu|context_menu)\(/ && /\.rs:[0-9]+:/ { if (site && !sized) print site; site=$0; sized=0 }
  /fit_menu|\.width\(|menu_begin|set_width|set_min_width|choice_menu_width/ { sized=1 }
  END { if (site && !sized) print site }')
[ -z "$menus" ] && ok "every menu sizes itself" \
  || fail "size these menus (widgets::fit_menu, or .width(…)):
$menus"

# Never the open-folder icon (AGENTS.md, Work): a plain folder shows a folder,
# folder--add picks a file. build.rs turns every file in the folder into an icon.
if need assets/icons/carbon; then
  [ ! -e assets/icons/carbon/folder--open.svg ] && ok "no folder--open icon" \
    || fail "assets/icons/carbon/folder--open.svg: use folder or folder--add"
fi

# --- Text ids match the code -----------------------------------------------------------
# Every id the code asks the Fluent file for exists in it, and every id in it is named in
# the code, so text removed from the app (or a typo) can't linger or show as a raw id.
# Ids are looked up as string literals (`t("id")`, `t_args("id", …)`, id tables); one
# built with format! would show here as unused. i18n.rs is left out of the first check:
# its test asks for an id that doesn't exist on purpose.
if need assets/i18n/en/seraphim.ftl; then
  ids=$(tr -d '\r' < assets/i18n/en/seraphim.ftl | grep -oE '^[a-z][a-zA-Z0-9_-]*' | sort -u)
  unused=""
  for id in $ids; do
    grep -rqF --include='*.rs' "\"$id\"" crates || unused="$unused $id"
  done
  # rustfmt often puts the id on the line after `t_args(`: join each such line with
  # the next before matching.
  missing=$(find crates -name '*.rs' ! -name i18n.rs -exec awk '
      /(^|[^A-Za-z0-9_])t(_args)?\($/ { held = $0; next }
      held != "" { $0 = held $0; held = "" }
      { print }' {} + \
    | grep -oE '\bt(_args)?\(\s*"[a-z][a-zA-Z0-9_-]*"' \
    | grep -oE '"[^"]+"' | tr -d '"' | sort -u | while read -r id; do
      # A here-string, not a pipe: grep -q stops reading early, and under pipefail the
      # writer's SIGPIPE would count as "missing" now and then.
      grep -qx "$id" <<< "$ids" || printf ' %s' "$id"
    done)
  [ -z "$unused" ] && ok "every text id is used" \
    || fail "ids in seraphim.ftl that no code names (delete them):$unused"
  [ -z "$missing" ] && ok "every text id the code asks for exists" \
    || fail "ids the code asks for that seraphim.ftl lacks:$missing"
fi

# --- CI runs only the actions it was reviewed with ---------------------------------------
# A tag can be moved to other code, which would then run with the release's rights: each
# `uses:` names a full commit, its version in a comment.
WORKFLOW="${WORKFLOW:-.github/workflows/ci.yml}"
if need "$WORKFLOW"; then
  uses=$(tr -d '\r' < "$WORKFLOW" | grep -E '^[ -]*uses:')
  loose=$(grep -vE '@[0-9a-f]{40} # v[0-9]' <<< "$uses")
  if [ -z "$uses" ]; then fail "no actions found in $WORKFLOW"
  elif [ -z "$loose" ]; then ok "every action is pinned to a commit"
  else fail "actions not pinned to a commit (uses: owner/name@<40 hex> # v1.2.3): $loose"; fi
fi

# --- The instructions file stays short -------------------------------------------------
if need AGENTS.md; then
  lines=$(wc -l < AGENTS.md)
  [ "$lines" -le "$AGENTS_MAX" ] && ok "AGENTS.md is $lines lines (at most $AGENTS_MAX)" \
    || fail "AGENTS.md is $lines lines, the budget is $AGENTS_MAX: move detail to docs/"
fi

exit $failed

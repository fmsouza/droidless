#!/usr/bin/env bash
# Self-test for the project's lanekeep rules: every cases/bad/<rule>.* must trip droidless/<rule>
# (lanekeep/<rule> for a built-in rule this project configures), and no cases/good/* file may trip
# anything.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

# The built-in no-restricted-calls rule and the project's restricted-macro-calls rule must forbid
# the same calls; the macro rule cannot read the other rule's options, so compare them here.
config="$here/../lanekeep.json"
builtin_calls="$(jq -S -c '[.rules[] | select(type == "object" and .rule == "lanekeep/no-restricted-calls") | .options.restrictions] | add' "$config")"
macro_calls="$(jq -S -c '[.rules[] | select(type == "object" and (.rule | endswith("restricted-macro-calls.rule.ts"))) | .options.restrictions] | add' "$config")"
if [ -z "$builtin_calls" ] || [ "$builtin_calls" = null ] || [ "$builtin_calls" != "$macro_calls" ]; then
  echo "FAIL lanekeep.json: the restrictions of lanekeep/no-restricted-calls and restricted-macro-calls.rule.ts differ; keep the two lists identical" >&2
  exit 1
fi
# droidless-sys cannot inherit the workspace lints (`forbid(unsafe_code)` cannot be lifted), so it
# copies them; the copy must equal the workspace's apart from the three lines that allow `unsafe`
# and make each use of it explicit and documented.
python3 -I - "$here/../Cargo.toml" "$here/../crates/droidless-sys/Cargo.toml" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    workspace = tomllib.load(f)["workspace"]["lints"]
with open(sys.argv[2], "rb") as f:
    crate = tomllib.load(f).get("lints")
want = {
    "rust": {**workspace["rust"], "unsafe_code": "allow", "unsafe_op_in_unsafe_fn": "deny"},
    "clippy": {**workspace["clippy"], "undocumented_unsafe_blocks": "deny"},
}
if crate != want:
    print("FAIL crates/droidless-sys/Cargo.toml: its [lints] must equal the workspace's apart from "
          "unsafe_code = \"allow\", unsafe_op_in_unsafe_fn = \"deny\" and "
          "clippy::undocumented_unsafe_blocks = \"deny\"", file=sys.stderr)
    sys.exit(1)
PY
fixtures="$here/fixtures"
rm -rf "$fixtures/.lk-rules" && cp -R "$here/rules" "$fixtures/.lk-rules"
trap 'rm -rf "$fixtures/.lk-rules" "$fixtures/.lanekeep"' EXIT
out="$(cd "$fixtures" && lanekeep check --format json --no-cache 2>/dev/null || true)"
python3 - "$fixtures" <<PY "$out"
import json, os, sys
fixtures = sys.argv[1]
report = json.loads(sys.argv[2])
failed = False
builtin = {"no-restricted-calls"}
by_file, messages = {}, {}
for v in report.get("violations", []):
    rel = v["location"]["file"]
    by_file.setdefault(rel, set()).add(v["rule_id"])
    messages.setdefault((rel, v["rule_id"]), []).append(v["message"])
# A case is a file or a folder named <rule>[.<case>]; a bad case may name the message it must
# produce in a sibling <case>.expect file.
for kind in ("bad", "good"):
    root = os.path.join(fixtures, "cases", kind)
    for name in sorted(os.listdir(root)):
        if name.endswith(".expect"):
            continue
        path = os.path.join(root, name)
        base = name.split(".", 1)[0]
        rule = ("lanekeep/" if base in builtin else "droidless/") + base
        files = [path] if os.path.isfile(path) else [os.path.join(d, f) for d, _, fs in os.walk(path) for f in fs]
        rels = [os.path.relpath(f, fixtures) for f in files]
        hits = set().union(*(by_file.get(r, set()) for r in rels))
        said = [m for r in rels for m in messages.get((r, rule), [])]
        case = name if os.path.isdir(path) else os.path.splitext(name)[0]
        expect_path = os.path.join(root, case + ".expect")
        expected = open(expect_path).read().strip() if os.path.exists(expect_path) else None
        label = f"cases/{kind}/{name}"
        if kind == "bad" and rule not in hits:
            print(f"FAIL {label}: expected {rule}, got {sorted(hits) or 'nothing'}"); failed = True
        elif kind == "bad" and expected and not any(expected in m for m in said):
            print(f"FAIL {label}: expected a message with {expected!r}, got {said}"); failed = True
        elif kind == "good" and hits:
            print(f"FAIL {label}: expected clean, got {sorted(hits)}"); failed = True
        else:
            print(f"ok   {label}")
sys.exit(1 if failed else 0)
PY

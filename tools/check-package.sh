#!/bin/sh
# Checks the package with SolidCraft's plugin check and fails on any problem it reports, warnings
# included: the check itself exits 0 on a warning, such as an icon element SolidCraft won't draw.
# Reads the check's JSON report, which must have its "ok" and "problems" keys: a report without
# them fails too, so a change to the report can't turn this off.
# Usage: tools/check-package.sh <solidcraft-cli> <package folder or zip>
set -eu
cli=$1
package=$2
status=0
json=$("$cli" plugin check "$package" --json) || status=$?
printf '%s' "$json" | python3 -I -c '
import json, sys
d = json.load(sys.stdin)
problems = d["problems"]
if not isinstance(problems, list) or not isinstance(d["ok"], bool):
    sys.exit("plugin check: its report has no problems list or ok flag")
for p in problems:
    print("%s: %s: %s\n  fix: %s" % (p.get("severity"), p.get("field"), p.get("problem"), p.get("fix")), file=sys.stderr)
if problems or not d["ok"]:
    sys.exit("plugin check: %d problem(s), warnings included" % len(problems))
print("plugin check: no problems")
'
if [ "$status" -ne 0 ]; then
    echo "plugin check exited $status" >&2
    exit "$status"
fi

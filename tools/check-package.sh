#!/bin/sh
# Checks the package with SolidCraft's plugin check and fails on any problem it reports, warnings
# included: the check itself exits 0 on a warning, such as an icon element SolidCraft won't draw.
# Usage: tools/check-package.sh <solidcraft-cli> <package folder or zip>
set -eu
cli=$1
package=$2
"$cli" plugin check "$package"
"$cli" plugin check "$package" --json | python3 -I -c '
import json, sys
d = json.load(sys.stdin)
problems = d.get("problems", [])
for p in problems:
    print("%s: %s: %s" % (p.get("severity"), p.get("field"), p.get("problem")), file=sys.stderr)
if problems or not d.get("ok"):
    sys.exit("plugin check: %d problem(s), warnings included" % len(problems))
'

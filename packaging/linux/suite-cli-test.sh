#!/usr/bin/env bash
# Runs suite-cli ($1) without a screen: makes a model on the command line, takes it up again and
# writes a drawing of it (docs/headless.md).
set -euo pipefail
# (its own name says what it is: a link to the app is not followed)
program=$(realpath -s "$1")
work=$(mktemp -d)
cd "$work"
unset DISPLAY WAYLAND_DISPLAY
"$program" commands | grep -qx model.add
"$program" commands --json | python3 -c 'import json,sys; assert json.load(sys.stdin)["app"] == "suite"'
cat > steps.txt <<'STEPS'
# a room with a door
model.level={"levels":[{"name":"Ground","elevation":0}]}
model.add={"kind":"wall","level":"Ground","width":0.3,"closed":true,"at":[[0,0],[10,0],[10,8],[0,8]],"as":"walls"}
model.add={"kind":"door","in":"$walls.0","at":[2]}
STEPS
"$program" run --script steps.txt --out house.ifcx
[[ -s house.ifcx ]]
"$program" run --in house.ifcx --cmd model.list | grep -qi door
"$program" run --in house.ifcx --out house.ifc
[[ "$(head -c 13 house.ifc)" == ISO-10303-21\; ]]
# a wrong call is 2 and runs nothing, a command that fails is 1
status=0; "$program" run --cmd model.nope 2> /dev/null || status=$?
[[ $status == 2 ]]
status=0; "$program" run --in none.ifc --out x.ifcx 2> /dev/null || status=$?
[[ $status == 1 && ! -e x.ifcx ]]
echo "suite-cli works without a screen"

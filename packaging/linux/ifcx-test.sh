#!/usr/bin/env bash
# Checks that suite-cli ($1) loses nothing of an IFCX file it opens and saves, as every OpenAEC
# tool is checked (openaec/check/check_tool.py): makes a project with something of every kind in
# it (everything.txt), and saves that one and one of other programs again, without a change, with
# one, and with one while someone else saved the file too.
set -euo pipefail
program=$(realpath "$1")
here=$(realpath "$(dirname "$0")")
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
unset DISPLAY WAYLAND_DISPLAY
"$program" run --script "$here/everything.txt" --out "$work/everything.ifcx" > /dev/null
python3 "$here/../../openaec/check/check_tool.py" "$program" --ifcx-only --file "$work/everything.ifcx" \
  --change 'model.level={"levels":[{"name":"Check","elevation":9}]}' \
  --change 'drawing.manage={"action":"new_sheet","name":"Check"}'

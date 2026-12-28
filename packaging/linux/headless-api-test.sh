#!/usr/bin/env bash
# Starts open-bim-headless ($1) and makes a model and a drawing with it over HTTP, as
# docs/headless.md shows: a build that does not start or cannot do this is not released. Also run on
# Windows, in Git Bash.
set -euo pipefail
program=$(realpath "$1")
work=$(mktemp -d)
python=$(command -v python3 || command -v python)
export OPEN_BIM_TOKEN=a-token-for-this-test
"$program" --folder "$work" --port 0 > "$work/started" 2> "$work/log" &
pid=$!
trap 'kill $pid 2> /dev/null || true' EXIT
for _ in $(seq 1 100); do [[ -s "$work/started" ]] && break; sleep 0.2; done
url=$(sed -n 's/.*"url":"\([^"]*\)".*/\1/p' "$work/started")
[[ -n "$url" ]] || { echo "it did not start"; cat "$work/log"; exit 1; }
curl -sf "$url/health"; echo
[[ "$(curl -sf "$url/v1/health")" == *'"status":"ok"'* ]]
[[ "$(curl -sf "$url/v1/openapi.json")" == *'/v1/tools/model.add'* ]]
[[ "$(curl -s "$url/v1/tools")" == *'"error_code":"unauthorized"'* ]]
api() {
  local out status
  out=$(curl -s -w '\n%{http_code}' -H "Authorization: Bearer $OPEN_BIM_TOKEN" "$url/api/$1" -d "$2")
  status=${out##*$'\n'}
  [[ "$status" == 200 ]] || { echo "$1: $out"; exit 1; }
  echo "$1: ok"
}
api file.new '{"level": "Ground"}'
api model.add '{"kind": "wall", "width": 0.3, "closed": true, "at": [[0,0],[10,0],[10,8],[0,8]]}'
api drawings '{"action": "new_sheet", "name": "Plans"}'
plan=$(curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" "$url/api/drawings" -d '{"action": "list"}' | "$python" -c 'import json,sys; print(json.load(sys.stdin)["plans"][0]["name"])')
api drawings "{\"action\": \"place\", \"sheet\": \"Plans\", \"view\": \"$plan\"}"
api export_sheets '{"action": "export", "format": "pdf", "path": "plans.pdf"}'
api file.save '{"path": "house.ifcx"}'
curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" "$url/files/plans.pdf" -o "$work/fetched.pdf"
[[ "$(head -c 4 "$work/fetched.pdf")" == %PDF ]]
[[ -s "$work/house.ifcx" ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' "$url/api")" == 401 ]]
echo "a model and its drawing were made without a window"

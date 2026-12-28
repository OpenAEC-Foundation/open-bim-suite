#!/usr/bin/env bash
# Runs the image ($1) as a service runs it, on a file system it cannot write and with a gigabyte of
# memory, and makes a model, a drawing and a picture with it (docs/api.md).
set -euo pipefail
image=$1
key=$(openssl rand -hex 32)
hash=$(printf %s "$key" | sha256sum | cut -d' ' -f1)
id=$(docker run -d --read-only --tmpfs /tmp --memory 1g --cpus 2 -p 127.0.0.1:0:8765 -e API_KEY_SHA256="$hash" "$image")
trap 'docker logs "$id" | tail -20; docker rm -f "$id" > /dev/null' EXIT
url="http://$(docker port "$id" 8765 | head -1)"
for _ in $(seq 1 100); do curl -sf "$url/v1/health" > /dev/null && break; sleep 0.2; done
[[ "$(curl -sf "$url/v1/health")" == *'"status":"ok"'* ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' "$url/v1/tools")" == 401 ]]
api() {
  local out
  out=$(curl -s -w '\n%{http_code}' -H "Authorization: Bearer $key" "$url/v1/tools/$1" -d "$2")
  [[ "${out##*$'\n'}" == 200 ]] || { echo "$1: $out"; exit 1; }
  echo "$1: ok"
}
api file.new '{"level": "Ground"}'
api model.add '{"kind": "wall", "width": 0.3, "closed": true, "at": [[0,0],[10,0],[10,8],[0,8]]}'
api drawings '{"action": "new_sheet", "name": "Plans"}'
api export_sheets '{"action": "export", "format": "pdf", "path": "plans.pdf"}'
api app.screenshot '{"save_to": "view.png"}'
api file.save '{"path": "house.ifcx"}'
[[ "$(curl -sf -H "Authorization: Bearer $key" "$url/files/plans.pdf" | head -c 4)" == %PDF ]]
# the work folder by path: a file in, in a folder of its own, out again and away
file="$url/v1/files/models/a%20b.txt"
auth="Authorization: Bearer $key"
curl -sf -H "$auth" -X PUT --data-binary "a model" "$file" > /dev/null
[[ "$(curl -sf -H "$auth" "$file")" == "a model" ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' -H "$auth" -X DELETE "$url/v1/files/models")" == 409 ]]
curl -sf -H "$auth" -X DELETE "$file" > /dev/null
[[ "$(curl -s -o /dev/null -w '%{http_code}' -H "$auth" "$file")" == 404 ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' -H "$auth" --path-as-is "$url/v1/files/../etc/passwd")" == 403 ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' "$url/v1/files")" == 401 ]]
# not to be run as root, and an input that is not complete is no fault of the program
[[ "$(docker inspect -f '{{.Config.User}}' "$id")" == 10001 ]]
[[ "$(curl -s -o /dev/null -w '%{http_code}' -H "Authorization: Bearer $key" "$url/v1/tools/model.add" -d '{}')" == 422 ]]
echo "the image works"

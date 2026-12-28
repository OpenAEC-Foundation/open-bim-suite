#!/usr/bin/env bash
# Whether the platform in this container answers.
set -euo pipefail
port=${1:-8771}
exec 3<> "/dev/tcp/127.0.0.1/$port"
printf 'GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:%s\r\nConnection: close\r\n\r\n' "$port" >&3
read -r -t 4 _ status _ <&3
[[ "$status" == 200 ]]

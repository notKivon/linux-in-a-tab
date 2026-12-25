#!/bin/bash
# Opens Linux in the browser. Usage: ./start.sh [port]
cd "$(dirname "$0")"
port="${1:-8086}"
[ -d node_modules ] || npm install
(sleep 3; open "http://localhost:$port" 2>/dev/null || true) &
exec npx cf dev --port "$port"

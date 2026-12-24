#!/bin/bash
# Opens Linux in the browser. Usage: ./start.sh [port]
cd "$(dirname "$0")/web"
port="${1:-8086}"
(sleep 1; open "http://localhost:$port" 2>/dev/null || true) &
exec python3 -m http.server "$port" --bind 127.0.0.1

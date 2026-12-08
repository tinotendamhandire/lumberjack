#!/bin/sh
# Drop a marker into the running proxy log: sends F0 7D <n> F7 to "Axe Proxy"; the proxy logs and drops it.
f=$(mktemp); printf 'raw F0 7D %02X F7\nwait 50\n' "$1" > "$f"
"$(dirname "$0")/../desk/target/release/axe-desk" --port "Axe Proxy" --script "$f" >/dev/null 2>&1; rm -f "$f"

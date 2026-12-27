#!/usr/bin/env bash
# Starts a built Talcum.app with a small project, types, quits with ⌘Q right away
# and checks that the text was saved. Screenshots go to the second argument.
set -euo pipefail
app="$1"
out="$2"
mkdir -p "$out"
project="$(mktemp -d)/Smoke Test"
mkdir -p "$project/scenes"
cat > "$project/talcum.json" <<'JSON'
{"version":1,"title":"Smoke Test","chapters":[{"id":"c1","title":"Chapter 1","scenes":[{"id":"s1","title":"Opening","file":"s1.md"}]}]}
JSON
echo "The hoouse stood on a hill." > "$project/scenes/s1.md"

"$app/Contents/MacOS/talcum" "$project" > "$out/app.log" 2>&1 &
pid=$!
sleep 12
kill -0 "$pid"
screencapture -x "$out/1-started.png" || true
osascript <<'OSA'
tell application "System Events"
  set frontmost of (first process whose name is "talcum" or name is "Talcum") to true
  delay 1
  key code 125 using {command down}
  keystroke "Then she wrote this"
end tell
OSA
screencapture -x "$out/2-typed.png" || true
osascript -e 'tell application "System Events" to keystroke " and quit." & " " ' \
  -e 'tell application "System Events" to keystroke "q" using {command down}'
for _ in $(seq 20); do
  kill -0 "$pid" 2>/dev/null || break
  sleep 1
done
screencapture -x "$out/3-quit.png" || true
cat "$project/scenes/s1.md" "$out/app.log"
if kill -0 "$pid" 2>/dev/null; then
  echo "Talcum did not quit" >&2
  kill "$pid"
  exit 1
fi
grep -q "and quit\." "$project/scenes/s1.md" || { echo "The last words were not saved" >&2; exit 1; }

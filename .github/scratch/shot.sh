#!/bin/bash
# Temporary: launch Melo under Xvfb, search Videos, play the first result, capture screenshots.
set -u
APP="$1"; OUT="$2"; QUERY="$3"; mkdir -p "$OUT"
export DISPLAY=:99
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 2
pulseaudio --start --exit-idle-time=-1 >/dev/null 2>&1 || true
eval "$(dbus-launch --sh-syntax)"
export WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 MELO_LOG=info
"$APP" > "$OUT/app.log" 2>&1 &
PID=$!
for i in $(seq 1 30); do
  WID=$(xdotool search --onlyvisible --name "Melo" 2>/dev/null | head -1)
  [ -n "$WID" ] && break; sleep 1
done
echo "window: $WID"
sleep 4
xdotool windowactivate --sync "$WID" 2>/dev/null; xdotool windowsize "$WID" 1280 800; xdotool windowmove "$WID" 0 0
sleep 1
shot() { import -window root "$OUT/$1.png"; }
xdotool key ctrl+f; sleep 1.5
xdotool type --delay 40 "$QUERY"; sleep 0.5; xdotool key Return
sleep 8; shot 1-all
xdotool key Tab Tab Tab; sleep 0.5; xdotool key Return
sleep 8; shot 2-videos
xdotool key Tab Tab Tab Tab; sleep 0.5; shot 3-focused
xdotool key Return
sleep 30; shot 4-play
sleep 40; shot 5-later
kill $PID 2>/dev/null; exit 0

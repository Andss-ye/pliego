#!/usr/bin/env bash
# Prueba pliego en un herdr real sin pantalla: `open`, no duplicar, `@` y cerrar.
# Uso: herdr.sh <pliego> (con `herdr`, `jq` en el PATH).
set -euo pipefail

pliego=$(realpath "$1")
work=$(realpath "$(mktemp -d)")
board=$work/board.pliego
export HOME=$work/home PLIEGO_NO_UPDATE=1
mkdir -p "$HOME"
printf 'pliego 1\nbox api "API" 0 0 160 80\n' >"$board"

herdr server >"$work/server.log" 2>&1 &
server=$!
agent=""
view=""

finish() {
  local code=$?
  if ((code != 0)); then
    for pane in $agent $view; do
      echo "--- panel $pane"
      herdr pane read "$pane" --source visible || true
    done
    echo "--- servidor"
    tail -n 40 "$work/server.log"
  fi
  herdr server stop >/dev/null 2>&1 || true
  kill "$server" 2>/dev/null || true
  rm -rf "$work"
  exit "$code"
}
trap finish EXIT

# until_ok <qué> <comando…>: espera hasta 15 s a que el comando salga bien.
until_ok() {
  local what=$1
  shift
  for _ in {1..75}; do
    if "$@" >/dev/null 2>&1; then
      echo "ok: $what"
      return
    fi
    sleep 0.2
  done
  echo "falla: $what" >&2
  exit 1
}

panes() { herdr pane list --workspace "$workspace" | jq -r '.result.panes[].pane_id'; }
panes_are() { [[ $(panes | wc -l) -eq $1 ]]; }
viewer_runs() { pgrep -f "^$pliego $board --agent herdr:$agent\$"; }

until_ok "herdr responde" herdr workspace list
created=$(herdr workspace create --cwd "$work" --env PLIEGO_NO_UPDATE=1 --no-focus)
workspace=$(jq -er .result.workspace.workspace_id <<<"$created")
agent=$(jq -er .result.root_pane.pane_id <<<"$created")

herdr pane run "$agent" "'$pliego' open '$board'"
until_ok "open crea un panel" panes_are 2
until_ok "el tablero corre con el panel del agente" viewer_runs
view=$(panes | grep -vxF "$agent")

herdr pane run "$agent" "'$pliego' open '$board' > again.txt"
until_ok "el segundo open avisa que ya está abierto" grep -qxF "already open: $board" "$work/again.txt"
panes_are 2 || { echo "falla: el segundo open duplicó el panel" >&2; exit 1; }

# `cat` hace de agente: solo escribe la línea cuando le llega el Enter.
herdr pane run "$agent" "cat > request.txt"
until_ok "el agente espera" test -e "$work/request.txt"
herdr pane send-text "$view" "@"
herdr pane send-text "$view" "make it blue"
herdr pane send-keys "$view" enter
until_ok "@ llega al agente" grep -qxF "[pliego $board] make it blue" "$work/request.txt"

herdr pane send-text "$view" "q"
until_ok "al salir del tablero se cierra su panel" panes_are 1

# Sourced by every <app>/{setup,run,teardown}.sh after setting APP (the tldr command name).
# Environment in:  WORK  the work directory (fixtures.sh WORK must have run)
#                  BIN   the program binary (absolute path)
#                  WRAP  optional wrapper command prefix (e.g. the oracle recorder), may be empty
#                  VORTEX_TIMEOUT (default 60 s per example), VORTEX_HTTP_PORT (default 18080)
# Layout: $F = $WORK/fixtures (shared, read-only by convention), $A = $WORK/$APP (the app's
# state; HOME and every XDG dir live inside it), $O = $A/out (example outputs, emptied by
# reset_out at the start of run.sh), $A/logs/<n>.out (each example's stdout+stderr).
set -u
VORTEX_COMMON=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
: "${WORK:?set WORK to the work directory}"
: "${APP:?APP must be set before sourcing lib.sh}"
WORK=$(cd "$WORK" && pwd)
F=$WORK/fixtures
A=$WORK/$APP
O=$A/out
export F A O WRAP

WRAP=${WRAP:-}
if [ -n "${BIN:-}" ]; then
  case $BIN in /*) ;; *) BIN=$(command -v "$BIN") ;; esac
  export BIN
fi

# Nothing touches the real home: HOME, XDG dirs, TMPDIR inside the app dir.
export HOME=$A/home
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share \
       XDG_CACHE_HOME=$HOME/.cache XDG_STATE_HOME=$HOME/.local/state \
       XDG_RUNTIME_DIR=$A/run TMPDIR=$A/tmp
# Editors / browsers / pagers never wait for a human (generic rule E in REVIEW.md).
export EDITOR=true VISUAL=true GIT_EDITOR=true BROWSER=echo PAGER=cat GIT_PAGER=cat
export PATH=$A/stubs:$PATH
export LANG=C.UTF-8 LC_ALL=C.UTF-8 TZ=UTC
export SHELL=$(command -v bash)
export HISTFILE=$HOME/.bash_history
# Reproducible git metadata
export GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME="Vortex Workload" GIT_AUTHOR_EMAIL=vortex@example.com
export GIT_COMMITTER_NAME="Vortex Workload" GIT_COMMITTER_EMAIL=vortex@example.com
export GIT_AUTHOR_DATE="2024-03-01T12:00:00+00:00" GIT_COMMITTER_DATE="2024-03-01T12:00:00+00:00"
export HTTP_PORT=${VORTEX_HTTP_PORT:-18080}

# x ARGS...: the only way run.sh calls the program under test.
#   TMO (seconds) / SIG (signal) may be set per example (long-running examples use SIG=INT);
#   --foreground: the program may use the (pty) terminal like it would interactively.
x() { timeout --foreground -k 5 -s "${SIG:-TERM}" "${TMO:-${VORTEX_TIMEOUT:-60}}" ${WRAP:-} "$BIN" "$@"; }

# ex N 'command line': run tldr example N (stdin /dev/null unless the line pipes into x),
# in ${CWD:-$A} (created if missing), with pipefail; append "N RC" to $WORK/$APP.status.
# stdout/stderr are a pseudo-terminal (120x40, common/pty_run.py), as for a user typing the
# example in a terminal (rule T in REVIEW.md); the session is logged to $A/logs/N.out. The
# pty is the example's controlling terminal, so nothing can reach the user's real terminal.
# Per-example options (prefix assignments): TTYIN=1 - stdin is the pty too (live views that need
# a terminal on stdin; nobody types); KEYS='...' (printf %b escapes) - stdin is the pty and these
# keystrokes are typed after KEYS_DELAY (2) s, only for interactive shell sessions (rule K);
# PTY=0 - output to a plain file instead, in a new session without a controlling terminal.
export TERM=${VORTEX_TERM:-xterm-256color}
ex() {
  local n=$1 rc
  mkdir -p "$A/logs" "${CWD:-$A}"
  export -f x
  if [ "${PTY:-1}" = 1 ]; then
    EX_IN=/dev/null; [ "${TTYIN:-0}" = 1 ] || [ -n "${KEYS:-}" ] && EX_IN=/dev/tty
    EX_IN=$EX_IN EX_CMD=$2 EX_CWD=${CWD:-$A} python3 -I "$VORTEX_COMMON/pty_run.py" \
      "$A/logs/$n.out" "$(printf '%b' "${KEYS:-}")" "${KEYS_DELAY:-2}" -- \
      bash -c 'set -o pipefail; cd "$EX_CWD" && eval "$EX_CMD" <"$EX_IN"' </dev/null >/dev/null 2>&1
  else
    EX_CMD=$2 EX_CWD=${CWD:-$A} setsid -w bash -c 'set -o pipefail; cd "$EX_CWD" && eval "$EX_CMD"' \
      </dev/null >"$A/logs/$n.out" 2>&1
  fi
  rc=$?
  echo "$n $rc" >>"$WORK/$APP.status"
  printf '[%s #%s] rc=%s\n' "$APP" "$n" "$rc" >&2
}

reset_out() { rm -rf "$O"; mkdir -p "$O"; }

# fresh app dir: HOME/XDG dirs, stub browser openers, git identity, a shell history
prepare_app() {
  rm -rf "$A" "$WORK/$APP.status"
  mkdir -p "$A" "$O" "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" \
           "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR" "$TMPDIR" "$A/stubs" "$A/logs"
  chmod 700 "$XDG_RUNTIME_DIR"
  local s
  for s in xdg-open sensible-browser x-www-browser www-browser gio; do
    printf '#!/bin/sh\necho "[stub %s] $*"\n' "$s" >"$A/stubs/$s"; chmod +x "$A/stubs/$s"
  done
  printf '[user]\n\tname = Vortex Workload\n\temail = vortex@example.com\n[init]\n\tdefaultBranch = main\n[advice]\n\tdetachedHead = false\n' >"$HOME/.gitconfig"
  cp "$F/history/bash_history" "$HOME/.bash_history"
}

# copy a fixture into the app dir (for examples that modify their input)
copy_fixture() { rm -rf "$2"; cp -a "$F/$1" "$2"; }

# start a background process detached from this shell; pid written to $1
start_bg() { local pidf=$1; shift; setsid "$@" </dev/null >>"$A/logs/bg.$(basename "$pidf" .pid).log" 2>&1 & echo $! >"$pidf"; }
stop_bg() { local p; [ -f "$1" ] && p=$(cat "$1") && kill "$p" 2>/dev/null; sleep 0.5; [ -n "${p:-}" ] && kill -9 "$p" 2>/dev/null; rm -f "$1"; return 0; }

# the shared local HTTP server (fixtures/server/http_server.py, docroot fixtures/www)
start_http() {
  start_bg "$A/http.pid" python3 -I "$F/server/http_server.py" "$HTTP_PORT" "$F/www"
  local i; for i in $(seq 50); do
    python3 -I -c "import socket,sys; socket.create_connection(('127.0.0.1',$HTTP_PORT),0.2)" 2>/dev/null && return 0
    sleep 0.1
  done
  echo "http server did not start on $HTTP_PORT" >&2; return 1
}
stop_http() { stop_bg "$A/http.pid"; }

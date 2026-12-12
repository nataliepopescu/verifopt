#!/usr/bin/env bash
# atuin setup - tldr pages/common/atuin.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=atuin; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
. "$(dirname "${BASH_SOURCE[0]}")/../common/atuin_env.sh"
mkdir -p "$XDG_CONFIG_HOME/atuin"
# client: sync with a local atuin server (rule U: account examples use a local server)
cat >"$XDG_CONFIG_HOME/atuin/config.toml" <<EOT
sync_address = "http://127.0.0.1:$ATUIN_PORT"
auto_sync = false
update_check = false
EOT
cat >"$XDG_CONFIG_HOME/atuin/server.toml" <<EOT
host = "127.0.0.1"
port = $ATUIN_PORT
open_registration = true
db_uri = "sqlite://$A/atuin-server.db"
EOT
touch "$A/atuin-server.db"
start_bg "$A/server.pid" "$BIN" server start
for i in $(seq 50); do
  python3 -I -c "import socket; socket.create_connection(('127.0.0.1',$ATUIN_PORT),0.2)" 2>/dev/null && break
  sleep 0.2
done

# sccache state inside the app dir, on its own port (never the user's server)
export SCCACHE_DIR=$A/sccache-cache SCCACHE_SERVER_PORT=${VORTEX_SCCACHE_PORT:-18226} SCCACHE_IDLE_TIMEOUT=120
export SCCACHE_ERROR_LOG=$A/logs/sccache-server.log

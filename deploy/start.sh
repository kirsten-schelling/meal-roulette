#!/bin/sh
set -eu

mkdir -p /data/tailscale /var/run/tailscale

tailscaled \
  --tun=userspace-networking \
  --state=/data/tailscale/tailscaled.state \
  --socket=/var/run/tailscale/tailscaled.sock &

tailscale up --auth-key="${TS_AUTHKEY}" --hostname=meal-roulette

tailscale serve --bg 8080

# The wiki shares this machine to save the cost of a second one. It must never take this app down,
# and does not need the database.
env -u DATABASE_URL -u MIGRATE_DATABASE_URL /wiki/start.sh &
wiki=$!
unset WIKI_DEPLOY_KEY

/app/server &
app=$!
trap 'kill -TERM "$app" 2>/dev/null || true' TERM

status=0
wait "$app" || status=$?
kill -TERM "$wiki" 2>/dev/null || true
wait "$wiki" || true
exit "$status"

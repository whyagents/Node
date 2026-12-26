#!/bin/bash
# Runs the relay and the WHY record keeper side by side on one machine.
# When either one ends, the other is stopped and the machine restarts both.
set -u
relay_id="$(cyphes-relay --print-peer-id)" || exit 1

cyphes-relay &
KEEPER_DATA_DIR="$CYPHES_RELAY_DATA_DIR/keeper" \
KEEPER_RELAY_ADDR="/ip4/127.0.0.1/tcp/$CYPHES_RELAY_PORT/p2p/$relay_id" \
  why-keeper &

trap 'kill -INT $(jobs -p) 2>/dev/null; wait; exit 0' INT TERM
wait -n
echo "one of the two programs ended; stopping" >&2
kill -INT $(jobs -p) 2>/dev/null
wait
exit 1

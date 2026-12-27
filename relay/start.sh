#!/bin/bash
# Runs the relay and the WHY record keeper side by side on one machine.
# The computers need the relay to find each other, so it keeps running when the
# keeper ends; the keeper is started again. When the relay ends, everything stops
# and the machine starts afresh.
set -u
relay_id="$(cyphes-relay --print-peer-id)" || exit 1

start_keeper() {
  KEEPER_DATA_DIR="$CYPHES_RELAY_DATA_DIR/keeper" \
  KEEPER_RELAY_ADDR="/ip4/127.0.0.1/tcp/$CYPHES_RELAY_PORT/p2p/$relay_id" \
    why-keeper &
  keeper=$!
}

# TERM, because a program started with & ignores INT until it listens for it.
# One that does not end within five seconds is ended; the book survives that.
stop_all() {
  kill -TERM "$relay" "$keeper" 2>/dev/null
  for _ in {1..25}; do
    kill -0 "$relay" 2>/dev/null || kill -0 "$keeper" 2>/dev/null || return
    sleep 0.2
  done
  kill -KILL "$relay" "$keeper" 2>/dev/null
}

cyphes-relay &
relay=$!
start_keeper
trap 'stop_all; exit 0' INT TERM

while kill -0 "$relay" 2>/dev/null; do
  if ! kill -0 "$keeper" 2>/dev/null; then
    echo "the record keeper ended; starting it again" >&2
    start_keeper
  fi
  # In the background, so that a stop signal is answered at once.
  sleep 5 &
  wait $!
done
echo "the relay ended; stopping" >&2
stop_all
exit 1

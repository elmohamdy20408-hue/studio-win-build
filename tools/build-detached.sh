#!/bin/bash
# Guarded detached build for the 2GB box. Pre-build disk guard (>20% free),
# watchdog circuit breaker, OOM retry loop.
source /code/env.sh
cd /code/studio
export RUSTFLAGS="-L /code/syslinks"
FREE_PCT=$(df --output=avail,size / | tail -1 | awk '{print int($1*100/$2)}')
if [ "$FREE_PCT" -lt 20 ]; then
  echo "BUILD-EXIT=2 disk only ${FREE_PCT}% free" > /tmp/build-status.txt
  exit 2
fi
pkill -f build-watchdog.sh 2>/dev/null
setsid nohup /code/studio/tools/build-watchdog.sh > /tmp/watchdog.log 2>&1 < /dev/null &
for i in 1 2 3 4 5 6; do
  echo "=== attempt $i $(date) ===" >> /tmp/build-loop.log
  cargo build --locked -p concat >> /tmp/build.log 2>&1 && { echo "BUILD-EXIT=0" > /tmp/build-status.txt; exit 0; }
  [ -f /tmp/watchdog-tripped.txt ] && { echo "attempt $i paused by watchdog, waiting" >> /tmp/build-loop.log; sleep 60; continue; }
  echo "attempt $i failed (exit $?), retrying" >> /tmp/build-loop.log
  sleep 5
done
echo "BUILD-EXIT=1" > /tmp/build-status.txt

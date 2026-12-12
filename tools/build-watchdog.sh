#!/bin/bash
# Circuit breaker for heavy builds on the 2GB build box.
# Polls memory PSI, MemAvailable and disk use every 2s. Under pressure it
# SIGSTOPs cargo/rustc/linkers, commits any dirty work, writes a git bundle
# to /tmp and drops a flag the agent's wakes check so the bundle can be
# pushed to GitHub/Drive from outside the box. Resumes when pressure clears.
# Trip: MemAvailable < 300MB, or memory full avg10 > 10, or disk <20% free.
TRIPPED_FLAG=/tmp/watchdog-tripped.txt
STUDIO=${STUDIO_DIR:-/code/studio}
consec_clear=0
while true; do
  MA_KB=$(awk '/^MemAvailable:/{print $2}' /proc/meminfo)
  FULL10=$(awk '$1=="full"{split($2,a,"="); print a[2]}' /proc/pressure/memory 2>/dev/null)
  FULL10=${FULL10:-0}
  USED_PCT=$(df --output=pcent / 2>/dev/null | tail -1 | tr -dc '0-9')
  USED_PCT=${USED_PCT:-0}
  trip=""
  [ "$MA_KB" -lt 307200 ] 2>/dev/null && trip="MemAvailable=${MA_KB}kB"
  awk "BEGIN{exit !($FULL10 > 10)}" && trip="$trip psi_full_avg10=$FULL10"
  [ "$USED_PCT" -gt 80 ] 2>/dev/null && trip="$trip disk_used=${USED_PCT}%"
  if [ -n "$trip" ]; then
    consec_clear=0
    # Deadlock breaker: a SIGSTOPped rustc keeps its RSS forever and nothing
    # new allocates, so MemAvailable can sit below the trip line indefinitely
    # (observed 02:30-02:46 Nov 21: stuck at ~229MB for 16 min). If pressure
    # has not cleared ~60s after the stop, kill the stopped rustc/compiler
    # processes; stopped cargo survives and recompiles those crates on resume.
    if [ -f "$TRIPPED_FLAG" ] && [ -z "$DEADLOCK_KILL" ]; then
      TRIP_EPOCH=$(date -d "$(head -1 "$TRIPPED_FLAG" | awk '{print $1}')" +%s 2>/dev/null || echo 0)
      NOW_EPOCH=$(date +%s)
      if [ "$TRIP_EPOCH" -gt 0 ] && [ $((NOW_EPOCH - TRIP_EPOCH)) -ge 60 ]; then
        pkill -KILL -x rustc 2>/dev/null
        pkill -KILL -x ld 2>/dev/null; pkill -KILL -x ld.lld 2>/dev/null
        pkill -KILL -x mold 2>/dev/null
        echo "$(date -Is) deadlock-breaker: killed stopped rustc/linkers after 60s" >> "$TRIPPED_FLAG"
        DEADLOCK_KILL=1
      fi
    fi
    if [ ! -f "$TRIPPED_FLAG" ]; then
      echo "$(date -Is) TRIPPED: $trip" > "$TRIPPED_FLAG"
      pkill -STOP -x rustc 2>/dev/null; pkill -STOP -x cargo 2>/dev/null
      pkill -STOP -x ld 2>/dev/null; pkill -STOP -x ld.lld 2>/dev/null
      pkill -STOP -x mold 2>/dev/null
      if [ -d "$STUDIO/.git" ]; then
        git -C "$STUDIO" add -A 2>/dev/null
        git -C "$STUDIO" diff --cached --quiet 2>/dev/null || \
          git -C "$STUDIO" commit -qm "watchdog checkpoint $(date -Is)" 2>/dev/null
        git -C "$STUDIO" bundle create /tmp/watchdog-checkpoint.bundle --all 2>/dev/null
      fi
      echo "$(date -Is) build stopped, checkpoint bundled" >> "$TRIPPED_FLAG"
    fi
  else
    if [ -f "$TRIPPED_FLAG" ]; then
      consec_clear=$((consec_clear+1))
      if [ "$consec_clear" -ge 5 ]; then
        pkill -CONT -x rustc 2>/dev/null; pkill -CONT -x cargo 2>/dev/null
        pkill -CONT -x ld 2>/dev/null; pkill -CONT -x ld.lld 2>/dev/null
        pkill -CONT -x mold 2>/dev/null
        echo "$(date -Is) RESUMED after ${consec_clear} clear checks" >> "$TRIPPED_FLAG"
        rm -f "$TRIPPED_FLAG"
        consec_clear=0
        DEADLOCK_KILL=
      fi
    fi
  fi
  sleep 2
done

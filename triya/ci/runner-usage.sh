#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
#
# The runner's shape and what a job used of it, for choosing runner sizes (Tuist trial, 2026-12).
#   runner-usage.sh start   prints cores, memory and disk, then logs memory and disk every 30 s
#   runner-usage.sh report  prints the peaks (run it last, with `if: always()`)
# Never fails the job.
set -u
log="${RUNNER_TEMP:-/tmp}/triya-runner-usage.log"

case "${1:-}" in
  start)
    echo "runner: ${RUNNER_NAME:-?}  cores: $(nproc)  ImageOS: ${ImageOS:-?}"
    free -h || true
    df -h / "${GITHUB_WORKSPACE:-.}" 2>/dev/null || true
    swapon --show 2>/dev/null || true
    : > "$log"
    (
      while :; do
        mem=$(free -m | awk '/^Mem:/{print $3}')
        swap=$(free -m | awk '/^Swap:/{print $3}')
        disk=$(df -m "${GITHUB_WORKSPACE:-/}" | awk 'NR==2{print $3}')
        echo "$(date +%H:%M:%S) ${mem:-0} ${swap:-0} ${disk:-0}" >> "$log"
        sleep 30
      done
    ) > /dev/null 2>&1 &
    disown || true
    ;;
  report)
    if [ -s "$log" ]; then
      awk '{ if ($2>m) {m=$2; mt=$1} if ($3>s) s=$3; if ($4>d) d=$4; n++ }
        END { printf "peak memory used: %.1f GiB at %s; peak swap: %.1f GiB; peak disk used: %.1f GiB (%d samples)\n", m/1024, mt, s/1024, d/1024, n }' "$log"
      echo "::notice title=Runner usage (${RUNNER_NAME:-?}, $(nproc) cores)::$(awk '{ if ($2>m) m=$2; if ($4>d) d=$4 } END { printf "peak memory %.1f GiB, peak disk %.1f GiB", m/1024, d/1024 }' "$log")"
    else
      echo "no usage log"
    fi
    free -h || true
    df -h / "${GITHUB_WORKSPACE:-.}" 2>/dev/null || true
    ;;
  *)
    echo "usage: runner-usage.sh start|report" >&2
    ;;
esac
exit 0

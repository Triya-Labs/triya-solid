#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
#
# How much of a CI runner a job uses, to see whether the runner size still fits.
#   runner-usage.sh start   prints cores, memory and disk, then samples memory and disk every 10 s
#   runner-usage.sh report  prints the peaks as a notice (last step of the job, `if: always()`)
# Never fails the job.
set -u
log="${RUNNER_TEMP:-/tmp}/triya-runner-usage.log"

case "${1:-}" in
  start)
    echo "cores: $(nproc)"
    free -h
    df -h "${GITHUB_WORKSPACE:-.}"
    : > "$log"
    while :; do
      echo "$(date +%H:%M:%S) $(free -m | awk '/^Mem:/{print $3}') $(df -m "${GITHUB_WORKSPACE:-.}" | awk 'NR==2{print $3}')" >> "$log"
      sleep 10
    done > /dev/null 2>&1 &
    ;;
  report)
    if [ -s "$log" ]; then
      total=$(free -m | awk '/^Mem:/{print $2}')
      awk -v total="$total" -v cores="$(nproc)" '
        $2 > m { m = $2; at = $1 }
        $3 > d { d = $3 }
        END { printf "::notice title=Runner usage (%d cores)::peak memory %.1f of %.1f GiB at %s, peak disk %.1f GiB\n", cores, m/1024, total/1024, at, d/1024 }' "$log"
    else
      echo "no usage samples"
    fi
    ;;
  *)
    echo "usage: runner-usage.sh start|report" >&2
    ;;
esac
exit 0

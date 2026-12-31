#!/bin/bash
# modes.sh [PASSES]: the three end-to-end modes as they are, with where their time goes.
cd "$(dirname "$0")/.."
export WORKBENCH_CACHE="$(pwd -W)/${SPIKE_CACHE:-.build}" WORKBENCH_STEP=prebuilt
for pass in $(seq "${1:-1}"); do
  timeout 170 ./check.sh e2e -j 3 reparent properties daily | grep -E 'passed|^=='
  python tools/e2e_times.py "$WORKBENCH_CACHE/check" reparent properties daily | sed -n '1!p' | grep -v ^all
done

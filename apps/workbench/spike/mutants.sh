#!/bin/bash
# mutants.sh modes|verbs|actions [FAULT…]: which checks notice each planted fault (host/src/mutants.rs).
# A mode that has not passed after 30 s counts as having noticed: some wait for their limit.
cd "$(dirname "$0")/.."
how=$1; shift
[ $# -gt 0 ] || set -- none drop-row escape-drag press-row number-field undo-key pose default order paste-parent
for fault in "$@"; do
  export WORKBENCH_MUTANT=$fault
  if [ "$how" = modes ]; then
    WORKBENCH_MODE_LIMIT=30 spike/modes.sh > /dev/null 2>&1
    for mode in reparent properties daily; do
      if grep -q 'exit=0 ' ".build/check/$mode.result" 2>/dev/null; then said=PASS; else said=FAIL; fi
      echo "$fault modes $mode $said $(grep -m1 -A1 'panicked' ".build/check/$mode.editor.log" ".build/check/$mode.log" 2>/dev/null | tail -1 | cut -c1-150)"
    done
  else
    timeout 100 python spike/tests.py "$how" 1 2>&1 | grep -E 'PASS|FAIL|impossible|not as' | cut -c1-200 | sed "s/^/$fault /"
  fi
done

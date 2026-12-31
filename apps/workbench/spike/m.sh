#!/bin/bash
# m.sh LABEL < SCRIPT: one call of the agent. Notes its time, what it prints and how it ends in $SPIKE_WORK/calls.tsv.
script=$(cat); began=$(date +%s%N)
out=$(bash -c "$script" 2>&1); code=$?
spent=$(( ($(date +%s%N) - began) / 1000000 ))
printf '%s\t%s\t%s\t%s\n' "$1" "$spent" "${#out}" "$code" >> "$SPIKE_WORK/calls.tsv"
printf '%s\n[%s ms, exit %s]\n' "$out" "$spent" "$code"

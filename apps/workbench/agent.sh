#!/bin/sh
# What an agent runs while a person works in Workbench: `agent.sh help`, and docs/agent.md.
# The same as `gdsuite-workbench agent …`, in the build that open.sh made.
editor=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec "${WORKBENCH_CACHE:-$editor/.build}/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench" agent "$@"

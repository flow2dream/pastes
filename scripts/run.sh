#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
configuration="${1:-release}"
case "$configuration" in
    debug|Debug) configuration_dir=Debug; app_name="Pastes Rust Debug" ;;
    release|Release) source ./scripts/trial.sh; configuration_dir=Release; app_name="$trial_name" ;;
    *) echo 'Usage: scripts/run.sh [debug|release]' >&2; exit 2 ;;
esac

# Do not forcibly terminate another copy with unsaved captures or pending writes.
./scripts/build.sh "$configuration" development
/usr/bin/open "build/$configuration_dir/$app_name.app"

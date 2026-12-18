#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
configuration="${1:-debug}"
case "$configuration" in
    debug|Debug) configuration_dir=Debug ;;
    release|Release) configuration_dir=Release ;;
    *) echo 'Usage: scripts/run.sh [debug|release]' >&2; exit 2 ;;
esac

# Do not forcibly terminate another copy with unsaved captures or pending writes.
./scripts/build.sh "$configuration" development
/usr/bin/open "build/$configuration_dir/Pastes Dev.app"

#!/bin/bash
# Ask the exact bundle via LaunchServices. Directly invoking its Mach-O would
# risk reporting the Terminal's privacy permissions instead of the app's.
set -euo pipefail
if [[ $# -gt 1 ]]; then echo 'Usage: scripts/check-permissions.sh [path-to-trial.app]' >&2; exit 2; fi
if [[ $# == 1 ]]; then
    app="$1"
else
    source "$(dirname "$0")/trial.sh"
    app="$trial_app"
fi
app="$(cd "$app" && pwd -P)"
plist="$app/Contents/Info.plist"
bundle_id="$(/usr/bin/plutil -extract CFBundleIdentifier raw "$plist")"
# Legacy Pastes Dev builds lack the diagnostic flag and would launch normally.
version="$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$plist")"
case "$bundle_id" in
    com.pastes.app.pastes.rust|com.pastes.app.pastes.rust.debug|"com.pastes.app.pastes.rust.trial.$version") ;;
    *) echo 'Use a Pastes Rust trial or debug bundle with permission diagnostics.' >&2; exit 2 ;;
esac
/usr/bin/codesign --verify --deep --strict "$app"
work="$(mktemp -d "${TMPDIR:-/tmp}/Pastes-Access.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
# The app can finish before open -W obtains its PID. Wait for the completed
# single-line JSON report instead, so this command never waits on the main app.
/usr/bin/open -n -g --stdout "$work/result.json" --stderr "$work/err" "$app" --args --permission-status
for ((i=0; i<150; i++)); do
    if [[ -s "$work/result.json" ]] && /usr/bin/plutil -extract bundle raw -o - "$work/result.json" >/dev/null 2>&1; then break; fi
    /bin/sleep 0.1
done
if [[ ! -s "$work/result.json" ]]; then
    echo 'No permission report was returned.' >&2
    if [[ -f "$work/err" ]]; then cat "$work/err" >&2; fi
    exit 1
fi
read_field() { /usr/bin/plutil -extract "$1" raw -o - "$work/result.json"; }
test "$(read_field bundle)" = "$bundle_id"
test "$(read_field version)" = "$version"
test "$(cd "$(read_field path)" && pwd -P)" = "$app"
for flag in automaticPaste screenCapture; do
    case "$(read_field "$flag")" in true|false) ;; *) exit 1 ;; esac
done
cat "$work/result.json"

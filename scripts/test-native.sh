#!/bin/bash
set -euo pipefail
if [[ $# != 1 ]]; then echo 'Usage: scripts/test-native.sh <path to .app>' >&2; exit 2; fi
app="$1"
bin="$app/Contents/MacOS/pastes"
/usr/bin/codesign --verify --deep --strict "$app"
plist="$app/Contents/Info.plist"
source "$(dirname "$0")/trial.sh"
id="$(/usr/bin/plutil -extract CFBundleIdentifier raw "$plist")"
case "$id" in
    "$trial_id"|com.pastes.app.pastes.rust.debug)
        if [[ "$id" == com.pastes.app.pastes.rust.debug ]]; then
            display='Pastes Rust Debug'
        else
            display="$trial_name"
        fi
        test "$(/usr/bin/plutil -extract CFBundleDisplayName raw "$plist")" = "$display"
        test "$(/usr/bin/plutil -extract NSServices.0.NSPortName raw "$plist")" = "$display"
        test "$(/usr/bin/basename "$app")" = "$display.app"
        test ! -e "$app/Contents/Frameworks/Sparkle.framework"
        test "$(/usr/bin/plutil -extract SUEnableAutomaticChecks raw "$plist")" = false ;;
    com.pastes.app.pastes)
        test -f "$app/Contents/Frameworks/Sparkle.framework/Sparkle"
        test -s "$app/Contents/Resources/Sparkle-LICENSE.txt"
        test "$(/usr/bin/plutil -extract SUEnableAutomaticChecks raw "$plist")" = true ;;
    *) echo 'Unexpected bundle identifier' >&2; exit 1 ;;
esac
test "$(/usr/bin/plutil -extract NSServices.0.NSMessage raw "$plist")" = addToCaptureShelf
test "$(/usr/bin/plutil -extract NSServices.1.NSMessage raw "$plist")" = copySelectionToPastes
test "$(/usr/bin/plutil -extract NSServices.2.NSMessage raw "$plist")" = createInPastesFolder
test "$(/usr/bin/plutil -extract NSServices.2.NSPortName raw "$plist")" = "$(/usr/bin/plutil -extract CFBundleDisplayName raw "$plist")"
test "$(/usr/bin/plutil -extract CFBundleURLTypes.0.CFBundleURLSchemes.0 raw "$plist")" = pastes-new
test "$(/usr/bin/plutil -extract NSServices.1.NSPortName raw "$plist")" = "$(/usr/bin/plutil -extract CFBundleDisplayName raw "$plist")"
/usr/bin/plutil -lint "$app/Contents/Resources/zh-Hans.lproj/ServicesMenu.strings" "$app/Contents/Resources/en.lproj/ServicesMenu.strings"
test "$(/usr/bin/plutil -extract LSUIElement raw "$plist")" = true
test -s "$app/Contents/Resources/AppIcon.icns"
test -s "$app/Contents/Resources/DEPENDENCY_LICENSES.txt"
test "$(/usr/bin/plutil -extract LSMinimumSystemVersion raw "$plist")" = 26.0
version="$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$plist")"
test "$version" = "$trial_version"
build_number="$(awk '/^build-number =/ { print $3; exit }' "$trial_project/Cargo.toml")"
test "$(/usr/bin/plutil -extract CFBundleVersion raw "$plist")" = "$build_number"
plugin="$app/Contents/PlugIns/PastesFinder.appex"
info="$plugin/Contents/Info.plist"
/usr/bin/codesign --verify --strict "$plugin"
test "$(/usr/bin/plutil -extract CFBundleIdentifier raw "$info")" = "$id.finder"
test "$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$info")" = "$version"
test "$(/usr/bin/plutil -extract CFBundleVersion raw "$info")" = "$build_number"
test "$(/usr/bin/plutil -extract NSExtension.NSExtensionPointIdentifier raw "$info")" = com.apple.FinderSync
test "$(/usr/bin/plutil -extract NSExtension.NSExtensionPrincipalClass raw "$info")" = PastesFinderSync
finder="$plugin/Contents/MacOS/pastes-finder"
/usr/bin/lipo -verify_arch "$(/usr/bin/uname -m)" "$finder"
/usr/bin/otool -L "$finder" | /usr/bin/grep FinderSync.framework
test "$(/usr/bin/codesign -d --entitlements - --xml "$plugin" 2>/dev/null | /usr/bin/plutil -p - | /usr/bin/grep -c '"com.apple.security.app-sandbox" => true')" -eq 1
test "$("$bin" --version)" = "Pastes $version (Rust)"
/usr/bin/lipo -verify_arch "$(/usr/bin/uname -m)" "$bin"
/usr/bin/otool -l "$bin" | /usr/bin/awk '$1 == "minos" && $2 == "26.0" { ok = 1 } END { exit !ok }'
work="$(mktemp -d "${TMPDIR:-/tmp}/Pastes-tests.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
# Even an opted-in debug launch environment must have no effect on the two
# isolated modes. A real debug launch would reject this invalid board name.
export PASTES_DEBUG_PASTE=1 PASTES_DEBUG_PASTEBOARD='invalid/name'
export PASTES_DEBUG_DATA_DIRECTORY="$work/should-not-exist" PASTES_ZOOM_TRACE=1
"$bin" --integration-test
"$bin" --self-test "$work/previews"
test ! -e "$PASTES_DEBUG_DATA_DIRECTORY"
for preview in history history-four history-restored history-permission history-empty history-solid history-scrolled history-files history-files-search dark search search-empty \
        settings settings-en settings-small settings-allowed settings-contrast settings-shelf settings-about settings-keys \
        history-picked settings-new settings-rename ocr ocr-en screen-text screen-text-keys screen-text-ready screen-text-all tools multiline tools-export tools-applied \
        settings-recording about-en shortcuts zoom-log \
        shelf shelf-empty shelf-drop shelf-mixed shelf-files shelf-sources shelf-sources-en shelf-editor screenshot screenshot-start \
        shelf-adaptive shelf-removed shelf-privacy shelf-privacy-en \
        annotation-editor annotation-saving annotated text-empty text-editing text-edge text-export shelf-text floating floating-editor movie movie-floating; do
    test -s "$work/previews/$preview.png"
done

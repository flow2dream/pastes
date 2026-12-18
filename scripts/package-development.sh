#!/bin/bash
# Local, signed Dev application archive. Keeps production settings and Sparkle separate.
set -euo pipefail
cd "$(dirname "$0")/.."
./scripts/build.sh release development
app='build/Release/Pastes Rust.app'
/usr/bin/codesign --verify --deep --strict "$app"
plist="$app/Contents/Info.plist"
test "$(/usr/bin/plutil -extract CFBundleIdentifier raw "$plist")" = com.pastes.app.pastes.rust
test "$(/usr/bin/plutil -extract PASTESDevelopmentBuild raw "$plist")" = true
test ! -e "$app/Contents/Frameworks/Sparkle.framework"
version="$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$plist")"
arch="$(/usr/bin/lipo -archs "$app/Contents/MacOS/pastes")"
folder="build/releases/v$version"
mkdir -p "$folder"
archive="Pastes-Rust-$version-$arch.zip"
stage="$(mktemp -d build/.pastes-dev.XXXXXX)"
trap 'rm -rf "$stage"' EXIT
/usr/bin/ditto -c -k --norsrc --keepParent "$app" "$stage/$archive"
/usr/bin/ditto -x -k "$stage/$archive" "$stage/unpacked"
/usr/bin/codesign --verify --deep --strict "$stage/unpacked/Pastes Rust.app"
mv -f "$stage/$archive" "$folder/$archive"
(cd "$folder" && /usr/bin/shasum -a 256 "$archive" > "$archive.sha256" && /usr/bin/shasum -a 256 --check "$archive.sha256")
printf 'Development app archive: %s\n' "$folder/$archive"

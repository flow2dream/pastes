#!/bin/bash
set -euo pipefail

project_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
configuration="${1:-debug}"
variant="${2:-development}"
if [[ $# -gt 2 ]]; then
    printf 'Usage: %s [debug|release] [development|production]\n' "$0" >&2
    exit 2
fi
case "$configuration" in
    debug|Debug) configuration=debug; configuration_dir=Debug ;;
    release|Release) configuration=release; configuration_dir=Release ;;
    *) printf 'Usage: %s [debug|release] [development|production]\n' "$0" >&2; exit 2 ;;
esac
case "$variant" in
    development)
        # TCC identifies an ad hoc build by its binary hash. Debug and Release
        # must never compete for the same privacy row or relaunch target.
        if [[ "$configuration" == debug ]]; then
            app_name="Pastes Rust Debug"
            bundle_identifier="com.pastes.app.pastes.rust.debug"
        else
            source "$project_dir/scripts/trial.sh"
            app_name="$trial_name"
            bundle_identifier="$trial_id"
        fi
        development_build=true
        automatic_checks=false
        output_dir="$project_dir/build/$configuration_dir"
        ;;
    production)
        if [[ "$configuration" != release ]]; then
            printf 'Production applications require the release configuration.\n' >&2
            exit 2
        fi
        app_name="Pastes"
        bundle_identifier="com.pastes.app.pastes"
        development_build=false
        automatic_checks=true
        output_dir="$project_dir/build/Distribution"
        ;;
    *) printf 'Usage: %s [debug|release] [development|production]\n' "$0" >&2; exit 2 ;;
esac

version="$(awk -F'"' '/^version =/ { print $2; exit }' "$project_dir/Cargo.toml")"
build_number="$(awk '/^build-number =/ { print $3; exit }' "$project_dir/Cargo.toml")"
if [[ ! "$version" =~ ^[0-9]+(\.[0-9]+){0,2}$ || ! "$build_number" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
    printf 'Project marketing and build versions must be nonempty numeric versions.\n' >&2
    exit 2
fi

signing_identity="-"
signing_config="$project_dir/.pastes-signing-identity"
if [[ "${PASTES_SIGN_IDENTITY+x}" == x ]]; then
    signing_identity="$PASTES_SIGN_IDENTITY"
elif [[ -e "$signing_config" ]]; then
    if [[ ! -f "$signing_config" ]]; then
        printf '.pastes-signing-identity must be a single-line file.\n' >&2
        exit 2
    fi
    {
        IFS= read -r signing_identity || true
        signing_extra=""
        if IFS= read -r signing_extra || [[ -n "$signing_extra" ]]; then
            printf '.pastes-signing-identity must contain exactly one line.\n' >&2
            exit 2
        fi
    } < "$signing_config"
fi
if [[ "$signing_identity" != "-" && ! "$signing_identity" =~ ^[0-9A-Fa-f]{40}$ ]]; then
    printf 'Signing identity must be "-" or a 40-digit certificate SHA-1 hash.\n' >&2
    exit 2
fi

cd "$project_dir"
export MACOSX_DEPLOYMENT_TARGET=26.0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$project_dir/target}"
if [[ "$configuration" == release ]]; then
    cargo build --release --bin pastes --bin pastes-finder --locked
else
    cargo build --bin pastes --bin pastes-finder --locked
fi
bin_dir="$CARGO_TARGET_DIR/$configuration"
app_dir="$output_dir/$app_name.app"

# Stage a complete replacement before touching the previous build.
mkdir -p "$project_dir/build"
staging_dir="$(mktemp -d "$project_dir/build/.pastes-stage.XXXXXX")"
trap 'rm -rf "$staging_dir"' EXIT
staged_app="$staging_dir/$app_name.app"
mkdir -p "$staged_app/Contents/MacOS" "$staged_app/Contents/Resources" "$staged_app/Contents/Frameworks"
cp "$bin_dir/pastes" "$staged_app/Contents/MacOS/pastes"
cp "$project_dir/assets/Info.plist" "$staged_app/Contents/Info.plist"
resources="$staged_app/Contents/Resources"
cp "$project_dir/LICENSE" "$project_dir/THIRD_PARTY_NOTICES.md" "$resources/"
cp "$project_dir/docs/DEPENDENCY_LICENSES.txt" "$resources/"
if [[ "$variant" == production ]]; then
    # Same public Sparkle release as Pastes 1.2.1. No Swift package build.
    version_sparkle=2.10.1
    checksum=4c2e48a3e50ebcc2c88a58a4c7264a1a99c3c31857ce754357afb9cdb323022a
    mkdir -p build/cache
    archive="build/cache/Sparkle-$version_sparkle.zip"
    if [[ ! -s "$archive" ]]; then
        /usr/bin/curl -fLsS --proto '=https' --retry 3 --connect-timeout 20 --max-time 180 \
            "https://github.com/sparkle-project/Sparkle/releases/download/$version_sparkle/Sparkle-for-Swift-Package-Manager.zip" \
            -o "$staging_dir/Sparkle.zip"
        echo "$checksum  $staging_dir/Sparkle.zip" | /usr/bin/shasum -a 256 -c -
        mv "$staging_dir/Sparkle.zip" "$archive"
    fi
    echo "$checksum  $archive" | /usr/bin/shasum -a 256 -c -
    /usr/bin/ditto -x -k "$archive" "$staging_dir/sparkle"
    framework_dir="$staging_dir/sparkle/Sparkle.xcframework/macos-arm64_x86_64/Sparkle.framework"
    /usr/bin/ditto "$framework_dir" "$staged_app/Contents/Frameworks/Sparkle.framework"
    cp "$staging_dir/sparkle/LICENSE" "$resources/Sparkle-LICENSE.txt"
fi

plist="$staged_app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_identifier" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleName $app_name" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:0:NSMenuItem:default Add to $app_name Capture Shelf" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:0:NSPortName $app_name" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:1:NSMenuItem:default Copy to $app_name Clipboard" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:1:NSPortName $app_name" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:2:NSMenuItem:default New File in Folder with ${app_name}…" "$plist"
/usr/libexec/PlistBuddy -c "Set :NSServices:2:NSPortName $app_name" "$plist"
mkdir -p "$resources/zh-Hans.lproj" "$resources/en.lproj"
cat > "$resources/en.lproj/ServicesMenu.strings" <<EOF
"Copy to $app_name Clipboard" = "Copy to $app_name Clipboard";
"Add to $app_name Capture Shelf" = "Add to $app_name Capture Shelf";
"New File in Folder with ${app_name}…" = "New File in Folder with ${app_name}…";
EOF
cat > "$resources/zh-Hans.lproj/ServicesMenu.strings" <<EOF
"Copy to $app_name Clipboard" = "拷贝到 $app_name 剪贴板";
"Add to $app_name Capture Shelf" = "添加到 $app_name 图片架";
"New File in Folder with ${app_name}…" = "在此文件夹中新建文件… · $app_name";
EOF
/usr/bin/plutil -lint "$resources/zh-Hans.lproj/ServicesMenu.strings" "$resources/en.lproj/ServicesMenu.strings"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName $app_name" "$plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleExecutable pastes' "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $build_number" "$plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$plist"
/usr/libexec/PlistBuddy -c 'Set :LSMinimumSystemVersion 26.0' "$plist"
/usr/libexec/PlistBuddy -c "Add :PASTESDevelopmentBuild bool $development_build" "$plist"
/usr/libexec/PlistBuddy -c "Add :SUEnableAutomaticChecks bool $automatic_checks" "$plist"
/usr/libexec/PlistBuddy -c 'Add :SUAllowsAutomaticUpdates bool false' "$plist"
/usr/libexec/PlistBuddy -c 'Add :SUAutomaticallyUpdate bool false' "$plist"

iconset="$project_dir/assets/AppIcon.iconset"
if [[ "$variant" == development ]]; then
    "$bin_dir/pastes" --dev-iconset "$iconset" "$staging_dir/AppIcon.iconset"
    iconset="$staging_dir/AppIcon.iconset"
fi
/usr/bin/iconutil --convert icns --output "$staged_app/Contents/Resources/AppIcon.icns" "$iconset"
/usr/libexec/PlistBuddy -c 'Add :CFBundleIconFile string AppIcon' "$plist"
/usr/bin/plutil -lint "$plist"
if [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" != "$bundle_identifier" \
   || "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" != "$version" \
   || "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$plist")" != "$build_number" \
   || "$(/usr/libexec/PlistBuddy -c 'Print :PASTESDevelopmentBuild' "$plist")" != "$development_build" \
   || "$(/usr/libexec/PlistBuddy -c 'Print :SUEnableAutomaticChecks' "$plist")" != "$automatic_checks" \
   || "$(/usr/libexec/PlistBuddy -c 'Print :SUAllowsAutomaticUpdates' "$plist")" != false ]]; then
    printf 'Application metadata did not match the selected build variant.\n' >&2
    exit 1
fi

# This sandboxed extension only passes a directory hint to the host.
plugin="$staged_app/Contents/PlugIns/PastesFinder.appex"
mkdir -p "$plugin/Contents/MacOS"
cp "$bin_dir/pastes-finder" "$plugin/Contents/MacOS/pastes-finder"
plugin_plist="$plugin/Contents/Info.plist"
cp "$project_dir/assets/FinderInfo.plist" "$plugin_plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $bundle_identifier.finder" "$plugin_plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName $app_name" "$plugin_plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $build_number" "$plugin_plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$plugin_plist"
/usr/bin/plutil -lint "$plugin_plist" "$project_dir/assets/Finder.entitlements"
/usr/bin/codesign --force --sign "$signing_identity" --timestamp=none \
    --entitlements "$project_dir/assets/Finder.entitlements" "$plugin"
/usr/bin/codesign --verify --strict "$plugin"

# Sign nested executables and bundles before signing their containing app.
while IFS= read -r -d '' executable; do
    if [[ "$(/usr/bin/file -b "$executable")" == Mach-O* ]]; then
        /usr/bin/codesign --force --sign "$signing_identity" --timestamp=none \
            --preserve-metadata=identifier,entitlements,flags,runtime "$executable"
    fi
done < <(/usr/bin/find "$staged_app/Contents/Frameworks" -type f -perm -111 -print0)
while IFS= read -r -d '' bundle; do
    /usr/bin/codesign --force --sign "$signing_identity" --timestamp=none \
        --preserve-metadata=identifier,entitlements,flags,runtime "$bundle"
done < <(/usr/bin/find "$staged_app/Contents/Frameworks" -depth -type d \( -name '*.xpc' -o -name '*.app' -o -name '*.framework' \) -print0)
/usr/bin/codesign --force --sign "$signing_identity" --timestamp=none \
    "$staged_app"
/usr/bin/codesign --verify --deep --strict "$staged_app"

mkdir -p "$(dirname "$app_dir")"
if [[ -e "$app_dir" ]]; then
    rm -rf "$app_dir"
fi
mv "$staged_app" "$app_dir"
printf '\nBuilt: %s\n' "$app_dir"

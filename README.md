# Pastes for macOS · Rust

[中文说明](README_CN.md) · [Implementation and verification](docs/RUST.md) · [1.3.0 changes](docs/RELEASE-v1.3.0.md) · [Downloads](https://github.com/flow2dream/pastes/releases/latest)

Pastes keeps searchable clipboard history in the menu bar. Hang copied images and imported videos at the top of a display, annotate a screenshot or pull down a reference image that floats above your work.

The Rust rewrite is based on [Pastes 1.2.1](https://github.com/flow2dream/pastes/tree/10532c9f915acd7b7663db7f921d814bab05d9b1). It uses Rust 2024, native AppKit panels, ScreenCaptureKit, AVFoundation, AVKit and system SQLite.

**[Download Pastes 1.3.0 (build 14)](https://github.com/flow2dream/pastes/releases/download/v1.3.0/Pastes-1.3.0-arm64.dmg)** · Apple Silicon · macOS 26.0 or later · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.3.0/SHA256SUMS)

History and Settings share a rounded edge with transparent corners and no outer shadow. The history window fits the matching records, with pinned and recent items grouped separately. Search stays at the top as results change. Multi-line previews show up to two lines. Clicking a row pastes the full item.

Open Settings and switch on **Solid panels** to hide the document behind history and settings. This preference is local to Pastes. The default frosted panels also become opaque when macOS Reduce Transparency or Increase Contrast is enabled. The previews use synthetic data, backgrounds and permission states.

![Clipboard history in dark mode](docs/images/pastes-dark.png)

[History and settings over a white background](docs/images/pastes-white.png)

## Install or upgrade

1. Save pending edits and temporary screenshots. Quit the old app from the hammer menu. Open the DMG, drag `Pastes.app` into Applications and launch it there.
2. The production app keeps the SQLite database and capture shelf from 1.2.1. [Back up the data directory](#data-and-privacy) before upgrading. Trial data stays separate.
3. Click the hammer in the menu bar for history. Right-click to capture, import, show the shelf, open settings or quit.

The app uses the same Apple Development certificate as 1.2.1 and has no Developer ID notarization. To verify the download, put the DMG and checksum file in one folder and run `shasum -a 256 --check SHA256SUMS`.

To **update an earlier release**, right-click the hammer, open Settings and choose Check for Updates. The production app reads the [Sparkle feed](appcast.xml) and lets you review the update before installing. If the feed is unreachable, download the same DMG from [GitHub Releases](https://github.com/flow2dream/pastes/releases/tag/v1.3.0). Trial and debug builds have update checks disabled.

### Production and trial builds

Following the [build instructions](#build-and-test) with `make run` opens **Pastes Rust 1.3.0.app**, a separate trial build. The table lists the default shortcuts and identifiers for each build.

| Action | Pastes Rust trial | Pastes production |
| --- | --- | --- |
| History | ⌘⌥⇧V | ⌘⇧V |
| Shelf | ⌃⌥⇧T | ⌃⌥T |
| Screenshot | ⌃⌥⇧S | ⌃⌥S |
| Bundle ID | `com.pastes.app.pastes.rust.trial.1.3.0` | `com.pastes.app.pastes` |
| Preferences | `com.pastes.app.pastes.rust` | `com.pastes.app.pastes` |
| Data directory | `com.pastes.app.pastes.dev` | `com.pastes.app.pastes` |
| Software updates | Disabled | Sparkle 2.10.1 |

Both apps use the system clipboard. Their histories, media, preferences and permissions are separate. The trial keeps the earlier Pastes Dev history and reads its settings as fallbacks. Quit Pastes Dev and back up its directory before trying the new build. Local packages use ad hoc signatures by default and have no Developer ID notarization.

### Enable one-click paste

Click **Enable auto-paste** at the bottom of history, then allow **Pastes** (or **Pastes Rust 1.3.0** for the trial) under Privacy & Security → Accessibility. If macOS asks, quit and reopen this version. Right-click the hammer to open Settings. The Auto-paste and Screen capture cards at the top show each grant. Show in Finder locates the running build. Screen Recording is a separate permission used for screenshots. Each versioned trial has its own privacy entry and keeps the earlier trial’s data and preferences. Rebuilding an ad hoc signed app may invalidate its grants.

The debug app is named **Pastes Rust Debug**. Its bundle identifier, preferences and data directory use `com.pastes.app.pastes.rust.debug`.

## How to use Pastes

### Clipboard history

Place the cursor in the destination, click the hammer, then click a history row to paste at the cursor or replace the selection. Click the search field or use ⌘⇧V (⌘⌥⇧V in the trial) to start typing a query. Return pastes the first match. Right-click and choose Copy to leave the destination unchanged. The context menu also offers pin and delete. Use the panel pin to keep the window open. Clearing history removes only unpinned records. The default history limit of 20 includes pinned records. Pins survive trimming. Set the limit to zero for unlimited history.

Plain text, RTF, clipboard pixels and Finder image files are supported. Ordinary file thumbnails are skipped. If Accessibility access is missing, history offers an enable button and still copies the item. Switching apps, clicking elsewhere or changing the clipboard cancels a pending paste.

### Capture shelf

![Pastes shelf with synthetic media](docs/images/pastes-shelf.png)

Enable the shelf in Settings. Reveal it with the keyboard or menu bar. Hovering over the top edge alone never opens it. Add items by copying images, dropping files, selecting Import, or using the **Add to Pastes Capture Shelf** Finder service. The trial service includes “Pastes Rust 1.3.0” in its name. Service imports are pinned.

- Hover over an image to preview. Click to copy, double-click to open, long-press to edit, or right-click for more actions. Delete removes the selected card. Use ⌘Z to undo a single removal or an entire left/right batch, including pinned items. Esc dismisses the shelf.
- Dragging out supplies a disposable file copy. Moving that copy in Finder or sending it to Trash removes the corresponding shelf item. Purge removed files to free their disk space permanently. Imported originals and clipboard history remain independent.
- Custom retention defaults to 20 unpinned items. Adaptive retention fits one row, with pins counting against capacity. Extra pins remain available by scrolling. Hiding images in history is only a display filter while the shelf is enabled.
- The optional screenshot watcher looks for stable, newly created images carrying the macOS capture marker. It leaves system shortcuts and screenshot destinations alone. Legacy preference recovery only restores settings still owned by an old Pastes capture inbox.

### Screenshots and floating references

![Screenshot annotation tools on a synthetic 2x display](docs/images/pastes-annotation-editor.png)

Displays are frozen before the selection overlays appear. Drag within one display. Adjust the edges and corners, drag the selection or press Space to select that display. Draw rectangles, ellipses, arrows and pen strokes or add text. Use the pointer to move or resize marks. Change color and stroke width, delete marks, undo with ⌘Z and redo with ⇧⌘Z. Esc or right-click cancels.

| Command | Result |
| --- | --- |
| Return or ⌘C | Copy the crop and add it to history and the shelf |
| ⌘S | Write only the PNG. Cancelling returns to the selection |
| Pin to screen | Keep a temporary reference. Closing it adds it to the shelf |

Drag a floating picture to move it. Click to select, then pinch to zoom around the pointer up to 400%. Wheel scrolling and two-finger panning do not resize the image. Right-click to copy the latest pixels, edit, return to the shelf or discard. A picture taken from the shelf preserves its identity and occupies no shelf slot while held. Failed returns leave the window open. Save pending edits and temporary screenshots before quitting.

In the shelf image editor, ⌘S updates the managed item while preserving its pin. ⇧⌘S saves and imports a separate copy. External source files are untouched. Videos can be played in a standard or floating player, and trimmed into a new movie with AVKit. Built-in capture is limited to still screenshots.

### Settings and permissions

![Settings and permissions](docs/images/pastes-settings-en.png)

[Shortcut controls](docs/images/pastes-shortcuts.png) · [Search](docs/images/pastes-search.png) · [Floating image](docs/images/pastes-floating.png)

Switch languages, request automatic paste access, change retention and customize all three shortcuts. Use a modifier combination or F1–F20. Esc cancels recording. Conflicting assignments keep the previous shortcut. ⌘W closes settings.

Automatic paste requires permission to post events. When Accessibility access is already authorized, an image with a matching size and an accessible source rectangle can animate from its position. A missing or unreliable rectangle falls back to a fade. Native capture needs screen recording permission. Folder access may be requested for the optional watcher. macOS manages login item approval. Permissions may need renewal after code signing changes.

## Data and privacy

The application stores `clipboard.sqlite` and `CaptureLibrary/` under `~/Library/Application Support/<data directory>/`. Back up the **whole directory while the app is stopped**, including any SQLite sidecar files. Preferences and macOS permissions are stored separately. The production app reuses the existing production directory directly. Limits can take effect at startup. The older SwiftData format from releases before 1.1 has no automatic importer.

If the media manifest cannot be read, Pastes keeps the damaged files and offers history without shelf writes. A database open failure is reported instead of resetting the store. To restore a backup, quit the app, preserve the affected files separately and restore a consistent directory snapshot.

The app has no account or clipboard upload service. Production update checks contact the configured feed on GitHub. Private, transient, auto-generated and 1Password pasteboard markers are honored. Unmarked sensitive data may still be recorded. The application does not encrypt its database or media files. Protect local storage and backups appropriately.

## Build and test

Install [Rust and Cargo](https://rustup.rs/) 1.90 or newer with rustfmt and Clippy, plus Apple Command Line Tools containing a macOS 26 or newer SDK. Run from the directory containing this branch’s `Cargo.toml`. A first build needs internet access for dependencies. No Swift build step or Xcode project is required.

```sh
make check
make test
make run
```

| Command | Output or scope |
| --- | --- |
| `make build` | `build/Debug/Pastes Rust Debug.app` |
| `make run` | Build and open the optimized Pastes Rust trial |
| `make run-debug` | Run Pastes Rust Debug with its own identity |
| `make permissions` | Check the existing trial through LaunchServices without rebuilding, prompting, pasting or capturing |
| `make release` | Optimized `build/Release/Pastes Rust 1.3.0.app` |
| `make distribution` | `build/Distribution/Pastes.app` with verified Sparkle framework |
| `make package-dev` | Signed development ZIP, re-extracted for verification, plus SHA-256 file |
| `make package` | arm64 DMG and `SHA256SUMS` under `build/releases/v1.3.0/` |
| `make check` | Formatting and Clippy with warnings as errors |
| `make test-core` | Rust tests and offline validator tests |
| `make test-native` | Development bundle, signatures, native event loop and isolated fixtures |
| `make test` | Both test suites |

Quit an existing development instance before relaunching a new build. `make run` does not force a running copy to quit.

Native tests require a graphical macOS session. They use private temporary stores, named pasteboards, rendered images and a synthetic movie. They do not record the desktop, send keystrokes or request operating system permissions. See [verification notes and remaining manual checks](docs/RUST.md).

Set `PASTES_SIGN_IDENTITY` to a local signing certificate’s 40-character SHA-1 fingerprint, or place that fingerprint on one line in the ignored file `.pastes-signing-identity`. The environment variable takes precedence. Without a configured identity, the build uses ad hoc signing. The build does not install, notarize, upload or publish the application.

After signing the update and preparing a matching local feed, validate the DMG offline.

```sh
cargo run --locked --example validate-update -- appcast.xml path/to/Pastes.dmg
```

The tool checks the declared byte length and Ed25519 signature using the checkout’s trusted key before mounting a private copy read-only. It verifies the bundle identifier, code signature, build and display versions, feed title, minimum macOS version and embedded public key. The Sparkle enclosure points to the same DMG as the GitHub release.

## License

[Pastes MIT license](LICENSE) · [Tendedero and Sparkle notices](THIRD_PARTY_NOTICES.md) · [Rust dependency notices](docs/DEPENDENCY_LICENSES.txt)

# <img src="assets/AppIcon.iconset/icon_128x128.png" width="48" alt="" /> Pastes for macOS · Rust

[中文说明](README_CN.md) · [Implementation and verification](docs/RUST.md) · [1.5.0 changes](docs/RELEASE-v1.5.0.md) · [Downloads](https://github.com/flow2dream/pastes/releases/latest)

Pastes keeps searchable clipboard history for text, images, files, folders and videos in the macOS menu bar. Keep images, videos and links to files or folders at the top of a display, annotate a screenshot or pull down a reference image that floats above your work.

The Rust rewrite is based on [Pastes 1.2.1](https://github.com/flow2dream/pastes/tree/10532c9f915acd7b7663db7f921d814bab05d9b1). It uses Rust 2024, native AppKit panels, ScreenCaptureKit, AVFoundation, AVKit and system SQLite.

**[Download the stable release, Pastes 1.5.0 (build 17)](https://github.com/flow2dream/pastes/releases/download/v1.5.0/Pastes-1.5.0-arm64.dmg)** · Apple Silicon · macOS 26.0 or later · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.0/SHA256SUMS)

**Source and trial version 1.6.1 (build 20)** fixes a hidden text prompt that could block the editor. Shelf collection for videos, files and folders remains optional. Clicking a file row copies the selection to the clipboard. Text and images still paste at the cursor. The screenshots use sample data in the trial. The published 1.5.0 release still pastes files on click.

<img src="docs/images/pastes-files.png" width="400" alt="Files, folders, video, PDF, audio, archive and a grouped selection" />

[Video search results](docs/images/pastes-files-search.png) · [Text history in dark mode](docs/images/pastes-dark.png)

Open Settings and switch on **Solid panels** to hide the document behind history and settings. This preference is local to Pastes. The default frosted panels also become opaque when macOS Reduce Transparency or Increase Contrast is enabled. The previews use synthetic data, backgrounds and permission states.

[History and settings over a white background](docs/images/pastes-white.png)

## Install or upgrade

1. Save pending edits and temporary screenshots. Quit the old app from the Pastes menu bar icon. Open the DMG, drag `Pastes.app` into Applications and launch it there.
2. The production app keeps the SQLite database and capture shelf from 1.2.1, 1.3.0 and 1.3.1. [Back up the data directory](#data-and-privacy) before upgrading. Trial data stays separate.
3. Click the duck in the menu bar to open history. Right-click to capture, import, show the shelf, open settings or quit.

The app uses the same Apple Development certificate as 1.3.1 and has no Developer ID notarization. To verify the download, put the DMG and checksum file in one folder and run `shasum -a 256 --check SHA256SUMS`.

To **upgrade to 1.5.0**, download the DMG from [GitHub Releases](https://github.com/flow2dream/pastes/releases/tag/v1.5.0). Settings → About → Check now lists signed updates from the [Sparkle feed](appcast.xml). If your version does not offer this release in the app, use the DMG above. Trial and debug builds have update checks disabled.

### Production and trial builds

Following the [build instructions](#build-and-test) with `make run` opens **Pastes Rust 1.6.1.app**, a separate trial build. The table lists the default shortcuts and identifiers for each build.

| Action | Pastes Rust trial | Pastes production |
| --- | --- | --- |
| History | ⌘⌥⇧V | ⌘⇧V |
| Shelf | ⌃⌥⇧T | ⌃⌥T |
| Screenshot | ⌃⌥⇧S | ⌃⌥S |
| Bundle ID | `com.pastes.app.pastes.rust.trial.1.6.1` | `com.pastes.app.pastes` |
| Preferences | `com.pastes.app.pastes.rust` | `com.pastes.app.pastes` |
| Data directory | `com.pastes.app.pastes.dev` | `com.pastes.app.pastes` |
| Software updates | Disabled | Sparkle 2.10.1 |

Both apps use the system clipboard. Their histories, media, preferences and permissions are separate. The trial keeps the earlier Pastes Dev history and reads its settings as fallbacks. Quit Pastes Dev and back up its directory before trying the new build. Local packages use ad hoc signatures by default and have no Developer ID notarization.

### Enable one-click paste

Click **Enable auto-paste** at the bottom of history, then allow **Pastes** (or **Pastes Rust 1.6.1** for the trial) under Privacy & Security → Accessibility. If macOS asks, quit and reopen this version. Right-click the Pastes menu bar icon and open Settings → General. Auto-paste and Screen capture show their respective permissions. Show in Finder locates the running build. Screen Recording is a separate permission used for screenshots. Each versioned trial has its own privacy entry and keeps the earlier trial’s data and preferences. Rebuilding an ad hoc signed app may invalidate its grants.

The debug app is named **Pastes Rust Debug**. Its bundle identifier, preferences and data directory use `com.pastes.app.pastes.rust.debug`.

## How to use Pastes

### Clipboard history

Place the cursor in the destination, click the Pastes menu bar icon, then click a text or image row to paste at the cursor or replace the selection. Click the search field or use ⌘⇧V (⌘⌥⇧V in the trial) to start typing a query. Return performs the first match’s default action. Right-click and choose Copy to leave the destination unchanged. The context menu also offers pin and delete. Use the panel pin to keep the window open. Clearing history removes only unpinned records. The default history limit of 20 includes pinned records. Pins survive trimming. Set the limit to zero for unlimited history.

Plain text, RTF, clipboard pixels and Finder image files are supported. File URLs take precedence over thumbnail previews. If Accessibility access is missing, history offers an enable button and still copies the item. Switching apps, clicking elsewhere or changing the clipboard cancels a pending paste.

### Files and folders

1. Select files, folders, videos or a mix in Finder and choose **Copy** (⌘C). **Duplicate** creates a separate item in place and leaves the clipboard untouched. In Simplified Chinese, these commands are 拷贝 and 复制 respectively.
2. Search Pastes by name, extension, path or type. Click a file row or press Return on the first result to copy the entire selection in order, even if only one file matched the search.
3. Press ⌘V at the destination, or right-click the row and choose **Paste into previous app**. You can also copy paths, show originals in Finder or add them to the shelf.

Finder’s Services menu includes **Copy to Pastes Clipboard** to send the selection to both the clipboard and history. The trial service name includes “Pastes Rust 1.6.1”. Service visibility is managed in System Settings → Keyboard → Keyboard Shortcuts → Services.

File records store local paths, types and file sizes at copy time. Pasting uses the current contents at those paths. Pastes does not traverse directories or duplicate video files. Pinning a record does not back up the originals. When a source is missing or inaccessible, Pastes cancels the entire paste and prompts you to copy again. Deleting history leaves the originals intact.

One decodable image still follows the image history and shelf preferences. Multiple images and mixed selections remain files. For a text-only destination, copy paths as newline-separated text. Video clips that lack local file URLs must be exported first.

### Capture shelf

![Folder, video, PDF, audio and archive cards on the shelf](docs/images/pastes-shelf-files.png)

[View the image shelf](docs/images/pastes-shelf.png)

In Settings → Shelf, **Collect copied videos** and **Collect copied files and folders** are independent and off by default. Enabling either also enables the shelf. Mixed selections remain a single history record, with one shelf card for each matching item. Right-click a file record to add the selection manually at any time.

<img src="docs/images/pastes-shelf-sources-en.png" width="400" alt="Independent video and file collection settings" />

- Cards with a link symbol use the original file. Adding the same path refreshes the card. Click or press ⌘C to copy, double-click to open and right-click to reveal in Finder. Removing or purging these cards leaves the originals untouched. Copy again after moving or renaming a file.
- Add files by dragging them onto the shelf, using Import, or invoking **Add to Pastes Capture Shelf** in Finder. The Finder service pins the resulting cards. Hover to preview an image, long-press to edit a picture or video or to reveal other files in Finder. Delete removes the selected card. ⌘Z undoes a removal. Esc dismisses the shelf.
- Dragging a linked item offers a copy to the receiving app without creating a staging file. Screenshots and older managed media still use disposable copies for dragging. Explicit video trimming creates a separate clip.
- Custom retention defaults to 20 unpinned items. Adaptive retention fits one row, with pins counting against capacity. Extra pins remain available by scrolling. Hiding images in history is only a display filter while the shelf is enabled.
- The optional screenshot watcher looks for stable, newly created images carrying the macOS capture marker. It leaves system shortcuts and screenshot destinations alone. Legacy preference recovery only restores settings still owned by an old Pastes capture inbox.

### Screenshots and floating references

![Screenshot annotation tools on a synthetic 2x display](docs/images/pastes-annotation-editor.png)

Choose **Text**, click inside the image or crop, and type one line. Adjust the size and color in the floating controls. Press Return, click Done or click outside the card to place the text. Escape or Cancel discards only the current text edit. The input method handles marked text first. Double-click an annotation during the same editing session to revise it. A single ⌘Z undoes the revision.

![Text field and live annotation preview](docs/images/pastes-text-editing.png)

Displays are frozen before the selection overlays appear. Drag within one display. Adjust the edges and corners, drag the selection or press Space to select that display. Draw rectangles, ellipses, arrows and pen strokes or add text. Use the pointer to move or resize marks. Change color and stroke width, delete marks, undo with ⌘Z and redo with ⇧⌘Z. Esc or right-click cancels.

Once text editing ends, the following commands apply to the capture.

| Command | Result |
| --- | --- |
| Return or ⌘C | Copy the crop and add it to history and the shelf |
| ⌘S | Write only the PNG. Cancelling returns to the selection |
| Pin to screen | Keep a temporary reference. Closing it adds it to the shelf |

Drag a floating picture to move it. Click to select, then pinch to zoom around the pointer up to 400%. Wheel scrolling and two-finger panning do not resize the image. Right-click to copy the latest pixels, edit, return to the shelf or discard. A picture taken from the shelf preserves its identity and occupies no shelf slot while held. Failed returns leave the window open. Save pending edits and temporary screenshots before quitting.

In the shelf image editor, ⌘S updates the managed item while preserving its pin. ⇧⌘S saves and imports a separate copy. External source files are untouched. Videos can be played in a standard or floating player, and trimmed into a new movie with AVKit. Built-in capture is limited to still screenshots.

### Settings and permissions

In Settings, click a tab or press ⌘1 through ⌘4 to switch between General, Shelf, Shortcuts and About. General shows permissions and language. Shelf controls media sources and retention. In Shortcuts, click a row to record a new binding. Changing tabs cancels the recording. About shows the version and project page.

<img src="docs/images/pastes-settings-en.png" width="488" alt="General settings and permissions" />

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
| `make release` | Optimized `build/Release/Pastes Rust 1.6.1.app` |
| `make distribution` | `build/Distribution/Pastes.app` with verified Sparkle framework |
| `make package-dev` | Signed development ZIP, re-extracted for verification, plus SHA-256 file |
| `make package` | arm64 DMG and `SHA256SUMS` under `build/releases/v1.6.1/` |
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

The tool checks the declared byte length and Ed25519 signature using the checkout’s trusted key before mounting a private copy read-only. It verifies the bundle identifier, code signature, build and display versions, feed title, minimum macOS version and embedded public key.

## License

[Pastes MIT license](LICENSE) · [Tendedero and Sparkle notices](THIRD_PARTY_NOTICES.md) · [Rust dependency notices](docs/DEPENDENCY_LICENSES.txt)

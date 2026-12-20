# Pastes 1.3.1

Pastes 1.3.1（构建 15）换上了戴蓝色耳机的小黄鸭。安装包适用于 **Apple Silicon Mac，macOS 26.0 或更高版本**。

## 这次改了什么

- **应用图标**在访达里显示挥翅的小黄鸭，16 和 32 像素的小图标使用鸭头特写，方便在列表里辨认。
- **菜单栏**使用单色鸭头图标，随系统背景切换深浅。单击打开剪贴板历史，右键可截图、打开图片架或进入设置。
- 菜单栏图标提供辅助功能名称，便于读屏软件识别 Pastes。中英文使用说明同步更新。

## 下载与升级

1. 下载下方的 **[Pastes-1.3.1-arm64.dmg](https://github.com/flow2dream/pastes/releases/download/v1.3.1/Pastes-1.3.1-arm64.dmg)**。保存临时截图和编辑，右键点击菜单栏中的 Pastes 图标并退出旧版。
2. 打开镜像，把 `Pastes.app` 拖入「应用程序」并替换旧版，然后从「应用程序」打开。正式版会沿用现有的历史记录、图片架和快捷键设置。
3. 应用沿用 1.3.0 的 Apple Development 证书签名，尚未进行 Developer ID 公证。可将 [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.3.1/SHA256SUMS) 和 DMG 保存到同一目录，运行 `shasum -a 256 --check SHA256SUMS` 校验。

[完整改动](https://github.com/flow2dream/pastes/compare/v1.3.0...v1.3.1) · [中文使用说明](https://github.com/flow2dream/pastes/blob/v1.3.1/README_CN.md)

## English

Pastes 1.3.1 (build 15) introduces a yellow duck wearing blue headphones. Finder uses a close-up at small sizes, and the menu bar shows a monochrome duck that adapts to the background. Click it to open clipboard history or right-click for screenshots, the capture shelf and settings. The menu bar image includes an accessibility label.

Requires an Apple Silicon Mac running macOS 26.0 or later. Save pending edits and quit Pastes, then drag the app from the DMG into Applications and replace the previous copy. The app uses the same Apple Development certificate as 1.3.0 and has not been notarized with Developer ID.

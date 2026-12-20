# Pastes 1.5.0

Pastes 1.5.0（构建 17）支持把访达里的文件、文件夹和视频存进剪贴板历史。比如一次复制封面、字幕和视频，稍后搜到视频名，单击这条记录就能把三项一起粘贴到目标文件夹。

适用于 **Apple Silicon Mac，macOS 26.0 或更高版本**。

## 主要变化

- **访达文件与多选**。文档、PDF、视频、音频、压缩包和文件夹都有对应的类型标识。多选按原顺序保留在一条记录里。单张可解码的图片继续按图片架偏好处理。
- **搜索与定位**。可以按文件名、路径、扩展名或类型搜索。即使命中的是组内第三个文件，也会显示它的名字和整组数量。右键选择「复制路径」「复制全部路径」或「在访达中显示」。
- **单击粘贴**。在访达打开目标文件夹，按 **⌘⇧V**，单击记录即可粘贴。也可以把文件粘贴到支持附件的应用。如果某个原件不可用，Pastes 会提示重新复制，保留当前剪贴板内容。
- **小黄鸭主题**。剪贴板、设置、截图标注、图片架、悬浮窗口和视频工具统一采用蓝黄配色。设置分为通用、图片架、快捷键和关于，支持 ⌘1 到 ⌘4 快速切换。

文件记录保存原路径、类型和复制时的文件大小。粘贴取原路径下的当前内容。固定记录不会备份文件，删除历史也不会删除原件。移动或重命名后请重新复制。

## 下载与升级

1. 下载 **[Pastes-1.5.0-arm64.dmg](https://github.com/flow2dream/pastes/releases/download/v1.5.0/Pastes-1.5.0-arm64.dmg)**。如果旧版检查更新没有显示 1.5.0，可以直接使用此安装包。
2. 保存临时截图和编辑，退出旧版。建议先[备份正式版数据](https://github.com/flow2dream/pastes/blob/v1.5.0/README_CN.md#数据与升级)。打开 DMG，将 `Pastes.app` 拖入「应用程序」并替换旧版，再从该目录启动。正式版沿用之前的正式版历史、图片架和偏好。试用版数据保持独立。
3. 应用沿用 1.3.1 的 Apple Development 证书签名，尚未进行 Developer ID 公证。可将 [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.0/SHA256SUMS) 与 DMG 放在同一目录，运行 `shasum -a 256 --check SHA256SUMS` 校验。

[完整改动](https://github.com/flow2dream/pastes/compare/v1.3.1...v1.5.0) · [中文使用说明](https://github.com/flow2dream/pastes/blob/v1.5.0/README_CN.md) · [界面预览](https://github.com/flow2dream/pastes/blob/v1.5.0/docs/images/pastes-files.png)

## English

Pastes 1.5.0 (build 17) adds Finder files, folders, videos, audio and archives to clipboard history. A mixed selection stays together in its original order. Find any member by name, path, extension or type, then click the row to paste the entire group. Right-click to copy paths or reveal the originals in Finder. The new duck theme extends to history, settings, capture and media tools.

File entries reference the original paths. If a source is missing, copy the selection again. Removing a record leaves the originals intact. A single decodable image still follows your image history and shelf settings.

Requires Apple Silicon and macOS 26.0 or later. Back up your data, save pending edits and quit Pastes. Drag the app from the DMG into Applications and replace the old version. Production history and shelf data carry over. The application uses the same Apple Development certificate as 1.3.1 and has not been notarized with Developer ID.

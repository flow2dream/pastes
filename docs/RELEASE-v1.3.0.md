# Pastes 1.3.0

[下载 DMG](https://github.com/flow2dream/pastes/releases/download/v1.3.0/Pastes-1.3.0-arm64.dmg) · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.3.0/SHA256SUMS) · [GitHub Release](https://github.com/flow2dream/pastes/releases/tag/v1.3.0)

Pastes 1.3.0 使用 Rust 和原生 AppKit 重写了 macOS 菜单栏应用。安装包适用于 **Apple Silicon，macOS 26.0 及以上**，构建号为 **14**。

## 从 1.2.1 升级后有哪些变化

- **单击粘贴**。先将光标放在目标输入框，再打开历史并单击记录，完整内容就会粘贴到原来的位置。搜索后按回车可粘贴第一条。切换应用或剪贴板内容再次变化时，Pastes 会取消这次粘贴，避免贴错位置。
- **历史面板**。固定项与最近复制的内容分组显示，长文本预览最多两行。面板高度随搜索结果变化，搜索框保持在原位。长列表只绘制当前可见的记录。
- **界面与可读性**。调整了白色背景上的文字对比度，统一历史和设置的圆角裁剪，去掉四角的黑色阴影。打开设置中的「实色面板」可以遮住后方文档。
- **权限提示**。设置分别显示自动粘贴和截图的授权状态。用「在访达中显示」可以定位当前运行的应用，避免给其他副本授权。
- **图片和视频**。保留顶部图片架、区域截图、标注、悬浮参考及视频裁剪。重画截图工具栏，标注导出时只保留图像和标记。

## 安装和数据

1. 下载 **`Pastes-1.3.0-arm64.dmg`**。先保存临时截图和未提交的编辑，从菜单栏退出旧版。打开镜像，将 `Pastes.app` 拖入「应用程序」，再从那里启动。
2. 从 1.2.1 正式版升级会沿用 SQLite 历史和图片架目录。建议升级前备份 `~/Library/Application Support/com.pastes.app.pastes/`。开发版和正式版的数据独立，旧版 SwiftData 历史不会自动迁移。
3. 默认快捷键为历史 **⌘⇧V**、图片架 **⌃⌥T**、截图 **⌃⌥S**。单击粘贴需要「辅助功能」，截图需要「录屏与系统录音」中的屏幕录制权限。若系统要求重新打开，请退出并重新启动同一份应用。

应用沿用 1.2.1 的 Apple Development 证书签名，**未做 Developer ID 公证**。请从本仓库下载并核对文件。将所附的 `SHA256SUMS` 和镜像放在同一目录，执行以下命令。

```bash
shasum -a 256 --check SHA256SUMS
```

构建前通过 53 项 Rust 测试，并对正式应用运行了原生界面、粘贴、截图标注与媒体处理的隔离测试。已验证镜像和应用签名。

[完整代码差异](https://github.com/flow2dream/pastes/compare/v1.2.1...v1.3.0) · [中文使用说明](../README_CN.md) · [反馈问题](https://github.com/flow2dream/pastes/issues)

## English

Pastes 1.3.0 (build 14) is a native Rust and AppKit rewrite. It improves one-click paste at the original insertion point, adapts history to the search results, adds a solid panel option and fixes dark corners on light backgrounds. The production app keeps the 1.2.1 SQLite and media directories. Trial data remains separate.

Download the arm64 DMG, quit the old app and drag Pastes into Applications. Requires Apple Silicon and macOS 26.0 or later. Signed with the same Apple Development certificate as 1.2.1. The app is not Developer ID notarized.

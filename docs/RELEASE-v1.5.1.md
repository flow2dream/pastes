# Pastes 1.5.1

**构建 30 · Apple Silicon · macOS 26.0 及以上**

[下载 Pastes-1.5.1-arm64.dmg](https://github.com/flow2dream/pastes/releases/download/v1.5.1/Pastes-1.5.1-arm64.dmg) · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.1/SHA256SUMS) · [中文使用说明](https://github.com/flow2dream/pastes/blob/v1.5.1/README_CN.md)

## 新功能与改进

- **多选后一次粘贴**。按住 ⌘ 点选第一条，再按需要的顺序选择其他记录，按回车提交。文字按顺序合并，图片可拼接，文件可整组拷贝。文件记录默认只拷贝，右键可选择粘贴到原应用。
- **保留原格式**。单条粘贴支持来源应用提供的 HTML、RTF、表格等格式，并保留代码缩进、空行和换行。按住 ⌥ 单击可临时粘贴纯文本。跨应用粘贴的效果取决于目标应用，保留表格格式时建议单条粘贴。
- **直接在屏幕上选字**。按 ⌃⌥O，在原画面上单击一行或拖选文字，按 ⌘C 复制。识别在本机进行。截图编辑器新增编号、荧光笔、遮挡、马赛克、擦除和拼图。文字标注可原地编辑。开始截图时，已打开的 Pastes 面板会保留在画面中，截图前请留意隐私。
- **访达右键新建文件**。在桌面、访达窗口空白处或单个文件夹上选择「新建文件」，从 21 种格式中选一种即可创建。允许辅助功能后可直接在访达原地改名，也可以在选中文件后按回车改名。
- **图片架与设置**。可单独收集复制的视频、文件和文件夹。已上架的文件不在历史中重复展示。图片可选择「仅隐藏已上架」，旧版的图片隐藏偏好会保留。历史上限与图片架固定数量均可直接输入。权限状态自动刷新，菜单栏可直接搜索剪贴板。设置窗口不再遮住更新提示。

## 安装与升级

1. 保存编辑并退出旧版。建议先[备份数据](https://github.com/flow2dream/pastes/blob/v1.5.1/README_CN.md#数据与升级)。正式版沿用正式版历史、图片架和设置，开发版数据独立。
2. 打开 DMG，将 `Pastes.app` 拖到「应用程序」并替换旧版，从该目录启动。应用沿用 1.5.0 的 Apple Development 签名证书，尚未完成 Developer ID 公证。可把 DMG 与校验文件放在同一目录，运行 `shasum -a 256 --check SHA256SUMS` 验证下载。
3. 如需访达菜单，前往「设置 → 通用 → 访达扩展」，在系统设置中启用 **Pastes**。辅助功能用于自动粘贴和自动改名，录屏权限用于截图和屏幕取字。

[完整改动](https://github.com/flow2dream/pastes/compare/v1.5.0...v1.5.1) · [图片架设置预览](https://github.com/flow2dream/pastes/blob/v1.5.1/docs/images/pastes-shelf-sources.png)

## English

Pastes 1.5.1 (build 30) supports ordered multi-selection, a single paste for multiple records and richer clipboard formats. Option-click to paste plain text. File records copy by default. Use the context menu to paste them explicitly. Table and document fidelity depends on the receiving application.

Press ⌃⌥O to select text directly on screen and ⌘C to copy it. Recognition runs on your Mac. Screenshot tools now include inline text editing, numbering, highlighting, covers, mosaic, erasing and stitching. Visible Pastes windows remain in the captured frame.

Create 21 file types directly in Finder and rename them inline. Enable the **Pastes** Finder extension under Settings → General. Accessibility is used for auto-paste and automatic renaming. Screen Recording is used for screenshots and on-screen text selection. The shelf can collect videos and files independently, filter duplicates, and keep a fixed or screen-dependent number of items. Older image visibility preferences are preserved.

Requires Apple Silicon and macOS 26.0 or later. Back up your data, save edits and quit the previous version before replacing it in Applications. The production app keeps its existing data. This release uses the same Apple Development certificate as 1.5.0 and has not been notarized with Developer ID.

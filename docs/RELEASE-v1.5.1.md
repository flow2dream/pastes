# Pastes 1.5.1

**构建 30 · Apple Silicon · macOS 26.0 及以上**

[下载安装包](https://github.com/flow2dream/pastes/releases/download/v1.5.1/Pastes-1.5.1-arm64.dmg) · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.1/SHA256SUMS) · [中文使用说明](https://github.com/flow2dream/pastes/blob/v1.5.1/README_CN.md) · [对比 1.5.0 与 1.5.1](https://github.com/flow2dream/pastes/compare/v1.5.0...v1.5.1)

从 **1.5.0（构建 17）** 升级后，可以把多条历史记录一次贴到光标处，直接在屏幕上选字，也可以在桌面或访达里右键新建文件。本次更新汇总了试用构建 18 至 29 中最终保留的功能和修复。

> **升级后请留意两处操作变化。** 对文件记录单击或按回车只会拷贝，切到目标位置后按 **⌘V** 粘贴。开始截图时，已打开的剪贴板、设置和图片架会留在画面中，分享截图前请检查私人内容。

## 多选后一次粘贴

- 打开历史，点「多选」或按住 **⌘** 点第一条，再按需要的顺序点选其余记录。按住 **⇧** 点选可连续选择，一次最多选 128 条。序号表示粘贴顺序，取消后重新选中会排到末尾。
- 选择过程中可以继续搜索。底栏显示有多少条已选记录在当前搜索结果之外。按回车或点底部按钮一次提交，按 Esc 退出多选。只想复制时，右键选「复制所选内容」。
- **文字**按选择顺序合并。相邻两段都没有换行时才补一个换行。兼容的 RTF 会保留样式，也可右键「以纯文本合并粘贴」。表格或复杂格式需要转成纯文本时，底部按钮会提前标明。
- **图片**按顺序拼成一张纵向长图。**文件和文件夹**按顺序合成一组，写入剪贴板供手动粘贴。文字、图片和文件需要分开选。遇到类型不兼容或记录失效时，面板会提示原因并停用相应操作。
- 合并后只发送一次粘贴。等待期间切换应用、点击别处或复制新内容，会取消待执行的粘贴。未授权辅助功能时仍可复制，再按 ⌘V 粘贴。

## 保留表格、文档和代码格式

- 单条粘贴会优先使用来源应用提供的原格式。除了原有 RTF，还可保存 HTML、RTFD、TSV、CSV、UTF-16 文本、链接、Markdown、源代码，以及部分 Office、iWork 等应用的数据。同一段文字的不同格式可以分别保留。
- 代码保留前导空格、Tab、空行和末尾换行。以文字复制的图片路径也会保留为文字。按住 **⌥** 单击，或右键选择「以纯文本粘贴」，可临时去掉样式。向终端粘贴前请留意末尾换行。
- 历史会标出「表格」和「部分格式」。部分格式数据超限或未能及时读取时，记录只能提供已保存的内容。原内容还在系统剪贴板时可直接使用。旧记录已丢失的格式无法补回。
- **需要保留 Excel 表格或 Word 排版时，建议一次粘贴一条。** 最终效果取决于来源和目标应用，公式、跨表引用和嵌入对象可能无法完整还原。

## 屏幕取字与图片搜索

- 把指针移到目标显示器，按 **⌃⌥O** 或右键点击菜单栏小黄鸭，选「屏幕取字」。直接在冻结的原画面上选字，识别完成前就可以开始拖动。工具栏可移动，识别结果不会自动弹出到另一个窗口。
- 单击选整行，在字上拖动可跨行连续选择，从空白处拖动或按住 **⌥** 拖动可框选，**⌘A** 全选。按 **⌘C**、回车或点「复制」，只把选中的文字写入剪贴板和历史。直接取字不会保存整张屏幕截图。
- 截图时按 **O** 可识别当前屏幕或已框选区域。已有标注、遮盖和拼图会先合成再识别。Esc 或右键退出取字，从截图编辑器进入时可返回原选区继续编辑。切换桌面或显示器配置变化后，迟到的识别结果不会写入剪贴板。
- 历史图片、图片架和悬浮图也可右键提取文字。需要修订时再点「校对…」，对照原图编辑，或切换「表格」按列复制为制表符分隔的内容。列是按位置推测的，请核对数字和空列。
- 识别使用 Mac 本机的 Vision。**设置 → 通用 → 搜索历史图片中的文字** 默认关闭。开启后在后台索引已有及新增的历史图片，主动搜索时也能找到因图片架设置而隐藏的匹配图片。关闭会清除文字索引，仍可手动取字。

## 截图、拼图与文字标注

- 框选截图和屏幕取字期间暂停图片架自动收起。取消或出错后恢复正常收起逻辑，已打开的 Pastes 窗口不会在截图开始时突然消失。
- 工具栏「…」新增连续编号（**N**）、高亮、实色遮盖、马赛克和按对象移除标注的橡皮擦。遮挡敏感信息请用实色遮盖。马赛克只适合视觉处理，另存的原图仍需单独管理。
- 在同一冻结画面中用「追加选区」拼接最多 16 块区域，可横排或竖排。**⌘Z** 可撤销标注或退回上一块。截图编辑器内按 **R** 可复用同一显示器的上次选区。
- 截图、图片架和悬浮图的文字标注都可原地编辑，修复了输入对话框被挡住、看似卡死的问题。支持实时预览、拖动调整行宽、8–96 点字号和颜色选择。输入框会避开画面边缘，导出时只保留标注内容。
- **⇧ + 回车**换行，回车或点击画布确认，Esc 取消当前文字修改。中文输入时优先处理输入法选词。双击本轮添加的文字可再次编辑，确认后可用 ⌘Z 一次撤销。

[查看文字标注示例](https://github.com/flow2dream/pastes/blob/v1.5.1/docs/images/pastes-text-editing.png)

## 在访达和桌面直接新建文件

1. 在「设置 → 通用」确认「启用新建文件」已打开。此开关默认开启，第一次使用时还需点「系统权限」里的「访达扩展」，在 macOS 中启用 **Pastes**。
2. 右键桌面、访达窗口空白处或一个文件夹，展开「新建文件」并选择格式。点击后立即在当前位置创建，右键文件夹时会建在该文件夹内。也可从访达工具栏进入。
3. 新文件由访达选中。已授权辅助功能时可立即输入名称，回车确认，Esc 保留默认名。未授权也能创建，选中文件后按回车即可开始改名。若默认名称已存在，会自动编号，如「未命名 2.docx」，原文件保持不变。

| 菜单位置 | 可选格式，共 21 种 |
| --- | --- |
| 新建文件 | 文本文档（.txt）、Markdown（.md）、Word 文档（.docx）、Excel 工作簿（.xlsx） |
| 更多格式 · 文本与数据 | .rtf、.csv、.tsv、.json、.xml、.yaml、.toml |
| 更多格式 · 网页与代码 | .html、.css、.py、.js、.ts、.rs、.swift、.java、.go、.cpp |

- 「更多格式」直接展开原生子菜单。Word 和 Excel 会生成可打开的空白文档。创建时不读写剪贴板，不弹出 Pastes 的格式、模板或命名窗口。菜单栏和全局快捷键里没有额外的新建入口。
- 切换应用、点击别处、选区改变或新建的文件被移动时，Pastes 会停止自动改名，避免影响其他文件。桌面堆栈挡住图标时，访达可能打开「桌面」文件夹定位新文件。
- 修复部分系统上访达右键菜单不出现或点击无响应的问题。还可选中一个普通文件夹，右键选择「服务 → 在此文件夹中新建文件…」，在系统菜单中选格式。关闭「启用新建文件」后，系统服务即使仍显示也不会创建文件。

## 文件记录与图片架

- **文件默认只拷贝。** 文件、文件夹和视频记录可单击或按回车拷贝，再到目标位置按 ⌘V。需要直接插入时右键选「粘贴到原应用」。原件缺失或无法访问会停止整组操作，保留当前剪贴板。
- **访达新增「拷贝到 Pastes 剪贴板」服务。** 一次选择的文件按原顺序存为一条历史，同时可用 ⌘V 粘贴。「添加到 Pastes 图片架」服务则会把所选项目上架并固定。单独用 ⌘C 拷贝一张可解码图片仍按图片偏好处理，多张图片或混合选择按文件组处理。
- **四种来源分别控制。** 除复制的图片、系统截图目录外，新增「收集复制的视频」和「收集复制的文件和文件夹」，两项默认关闭。也可在文件记录上右键选「加入图片架」或「全部加入图片架」。暂停图片架会保留来源偏好，手动开启任一来源会重新启用图片架。
- **文件卡片引用原件。** 链条图标表示只保存原路径，同一路径再次加入时更新现有卡片。单击或选中后按 ⌘C 拷贝，双击打开，右键可在访达中显示。长按普通文件可直接定位原件。拖出引用卡片只会拷贝，移除、撤销和清理都不会删除原件。原件移动或改名后请从新位置重新拷贝。
- **已上架的文件、文件夹和视频不在历史中重复展示。** 例如同时拷贝一个视频和一份 PDF，只收集视频时，历史里只显示 PDF。搜索、复制路径、拷贝和粘贴也只处理仍显示的部分。从架上拷贝不会新增重复的文件历史。
- **图片在历史中的显示可选三种模式。** 「设置 → 图片架 → 历史中的图片」可选「仅隐藏已上架」「显示全部」「隐藏全部」。新安装默认仅隐藏已上架。旧版开启隐藏的用户保留「隐藏全部」，可点「改为仅隐藏已上架」。旧版关闭隐藏的用户继续显示全部。
- 隐藏只影响列表显示，保留原分组和固定状态。按「仅隐藏已上架」规则，未上架、上架失败或已移出的项目在保留期内仍可见。关闭图片架后，仍在历史中的记录也会恢复显示。
- **保留数量可直接编辑。** 固定数量默认 20，输入正整数即可。自适应模式按屏幕一排的容量计算，切回固定模式时恢复上次填写的数量。卡片菜单只显示可用的方向和撤销操作。设置中会显示已移除的数量。没有可清理项时，「永久清理…」按钮会停用，有内容时仍需确认。

[查看文件卡片](https://github.com/flow2dream/pastes/blob/v1.5.1/docs/images/pastes-shelf-files.png) · [查看图片架设置](https://github.com/flow2dream/pastes/blob/v1.5.1/docs/images/pastes-shelf-sources.png)

## 设置、权限和菜单整理

- 设置窗口收窄到 436 点，保留「通用、图片架、快捷键、关于」四页。语言改用下拉菜单。历史记录上限默认 20，填 0 表示不限条数。历史上限和图片架固定数量均可原地输入，回车或移开焦点保存，Esc 取消。调低历史上限会清理超出的未固定项。
- 「系统权限」并列显示自动粘贴、截图权限和访达扩展。设置打开期间会自动检查，切回应用时立即刷新。历史底部的授权提示也会同步更新，无需手动刷新。
- 辅助功能已开但当前进程还不能发送按键时，自动粘贴显示「等待生效」。访达扩展区分「未启用」「已启用」和「运行中」。新建文件开关下方会提示缺少的授权或手动改名方法。
- 右键点击菜单栏小黄鸭，选「搜索剪贴板…」，即使历史已打开也会聚焦搜索框并选中原关键词。菜单栏不再显示「导入文件」，也不单列「重复上次选区」。导入文件可用图片架的 **＋** 或拖放，复用选区可在截图时按 **R**。
- 通用页去掉重复的框选截图按钮，图片架设置去掉显示和导入按钮。空架时点中央卡片截图，有内容后用右侧相机按钮。修复设置窗口挡住 Sparkle 更新提示的问题。

| 正式版默认快捷键 | 功能 |
| --- | --- |
| ⌘⇧V | 剪贴板历史 |
| ⌃⌥T | 顶部图片架 |
| ⌃⌥S | 框选截图 |
| ⌃⌥O | 屏幕取字（新增） |

四个组合键都可以在「设置 → 快捷键」修改。升级保留已有自定义组合，遇到冲突时保留原绑定。[查看通用设置](https://github.com/flow2dream/pastes/blob/v1.5.1/docs/images/pastes-settings.png)

## 安装、授权与数据

1. 保存未完成的编辑和临时截图。可先到「设置 → 关于 → 检查更新」。手动升级时请退出旧版，[备份正式版数据](https://github.com/flow2dream/pastes/blob/v1.5.1/README_CN.md#数据与升级)，打开 [Pastes-1.5.1-arm64.dmg](https://github.com/flow2dream/pastes/releases/download/v1.5.1/Pastes-1.5.1-arm64.dmg)，将 `Pastes.app` 拖到「应用程序」替换旧版，再从该目录启动。
2. 正式版沿用现有 SQLite 历史、图片架和偏好，试用版数据独立。1.1 之前的 SwiftData 历史不会自动迁移。旧版无法完整读取新增格式和文件卡片，请避免用不同版本交替写入同一份数据。
3. **辅助功能**用于自动粘贴和自动进入访达重命名。**屏幕录制**用于截图和屏幕取字。**访达扩展**用于右键新建菜单。请只为正在使用的 Pastes 授权，按 macOS 提示重新打开应用。
4. 安装包沿用 1.5.0 的 Apple Development 证书，尚未经过 Developer ID 公证。把 DMG 与 [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.1/SHA256SUMS) 放在同一目录，运行 `shasum -a 256 --check SHA256SUMS` 核验下载。

<details>
<summary>多格式历史的容量限制与隐私</summary>

单次复制最多保存 128 个项目，每项最多 48 种格式。文字上限为 8 MiB，单种格式上限为 32 MiB，整条记录的格式数据合计最多 64 MiB。未固定的多格式数据超过 512 MiB 时会从最早的未固定多格式记录开始清理。此限制与历史条数上限分别计算。

历史、可选的文字索引和图片架保存在本机。Pastes 不提供账户同步或应用层加密。历史中的文件引用只记录原路径和相关信息，固定记录或备份历史都不会备份外部原件。

</details>

<details>
<summary>从更早版本升级 · 历次正式版与主要变化</summary>

| 历史版本 | 当时加入或修复的功能 |
| --- | --- |
| [1.5.0](https://github.com/flow2dream/pastes/releases/tag/v1.5.0) | 访达文件、文件夹和视频进入历史。一次拷贝的多个项目组成一条记录，支持按路径和类型搜索、复制路径、定位原件。小黄鸭主题覆盖主要窗口。1.5.1 调整了文件的默认粘贴行为。 |
| [1.3.1](https://github.com/flow2dream/pastes/releases/tag/v1.3.1) | 小黄鸭应用图标、适配深浅背景的菜单栏图标和读屏名称。 |
| [1.3.0](https://github.com/flow2dream/pastes/releases/tag/v1.3.0) | 使用 Rust 和原生 AppKit 重写。改进单击粘贴、搜索后回车、面板高度、实色背景和分项权限提示。 |
| [1.2.1](https://github.com/flow2dream/pastes/releases/tag/v1.2.1) | 修复右键关闭悬浮图时切回其他桌面的问题。 |
| [1.2.0](https://github.com/flow2dream/pastes/releases/tag/v1.2.0) | 顶部图片架、截图标注、悬浮参考图、图片编辑、视频播放与裁剪、自定义快捷键和来源动画。 |
| [1.1.0](https://github.com/flow2dream/pastes/releases/tag/v1.1.0) | 换用 SQLite，改进连续复制、富文本记录、粘贴目标判断、权限提示和更新检查。 |
| [1.0.2](https://github.com/flow2dream/pastes/releases/tag/v1.0.2) | 从访达拷贝图片时优先读取原图，扩展图片格式支持并改进设置界面。 |
| [1.0.1](https://github.com/flow2dream/pastes/releases/tag/v1.0.1) | Sparkle 更新、面板置顶、快捷键冲突检测和开机启动设置，修复启动崩溃。 |
| [1.0.0](https://github.com/flow2dream/pastes/releases/tag/v1.0.0) | 菜单栏历史、文本和图片、固定收藏、搜索、记录上限与中英文界面。 |

</details>

<details>
<summary>English · Changes since Pastes 1.5.0</summary>

### Ordered paste and original formatting

- Click **Select** or ⌘-click a row, then click more rows or Shift-click a range. Numbers show the order. You can select up to 128 records, search without losing the selection and reselect a row to move it to the end. Press Return to submit, Esc to cancel or right-click to copy the selection.
- Text is joined in order, adding a newline only where needed. Compatible RTF retains its style. The button indicates plain-text merges for complex formats. Images stack vertically. Files copy as one ordered group. Select each kind separately. Changing the destination or clipboard cancels a pending paste.
- Single records can retain HTML, RTF, RTFD, TSV, CSV, links, code, Markdown and selected Office and iWork formats. Different formatting can distinguish otherwise identical text. Indentation, tabs, blank lines and trailing newlines are preserved. Option-click to paste plain text.
- **Table** and **Partial** labels flag spreadsheets and incomplete captures. Paste one record at a time for the best chance of preserving Excel and Word formatting. Receiving apps choose what to use. Formulas, cross-sheet references and embedded objects may not transfer. Older records cannot recover formats that were never saved.

### On-screen text selection and screenshots

- Press **⌃⌥O** on the desired display, or **O** while taking a screenshot. Click a line, drag across text, Option-drag a rectangle or press ⌘A. Press ⌘C or Return to copy only the selected text. Esc exits or returns to your crop and annotations. History, shelf and floating images also offer **Extract text…**.
- Recognition runs locally with Vision. Choose **Review** to edit text alongside the image or copy a table as TSV. Check inferred columns before using them. **Settings → General → Search text in history images** is off by default. Enabling it indexes existing and new history images locally. Disabling it clears the index and keeps manual recognition available.
- Visible Pastes windows stay in the captured frame. Shelf auto-hide pauses during capture and text selection. Check for private information before sharing. The **…** menu adds numbering (N), highlighting, opaque covers, mosaic and an object eraser. Use opaque covers for sensitive content. Join up to 16 areas horizontally or vertically and press R in the editor to reuse the last area on that display.
- Edit text inline in screenshots, shelf images and floating images. This fixes an obscured dialog that could make the editor appear frozen. Preview color and size, resize line width, use Shift-Return for a new line, Return to commit and Esc to cancel. Double-click to edit again. Input method composition takes priority.

### Finder and the shelf

- Enable the **Pastes** Finder extension in **Settings → General**. Right-click the desktop, a Finder window background or a single folder. **New File** creates a text, Markdown, Word or Excel document directly. **More Formats** expands to 17 other types. Finder also offers a toolbar entry and a folder service. Duplicate names are numbered automatically.
- With Accessibility access, Finder enters native rename mode. Otherwise, press Return on the selected file. Esc keeps its default name. Changing focus or selection stops automatic renaming. This release also addresses missing Finder menus and unresponsive menu actions.
- **File, folder and video records now copy by default.** Press ⌘V at the destination or use **Paste into previous app**. Missing originals stop the entire operation. Use the Finder services to copy a selection into one history record or to add and pin items on the shelf.
- Video and file collection are independent and off by default. Add items manually from history or use the shelf’s plus button or drag and drop. Reference cards point to the originals. Dragging out copies them. Removing cards leaves originals intact. Pausing the shelf preserves source preferences.
- History hides files already on the shelf. In mixed groups, the remaining files stay visible. Removing them or disabling the shelf reveals retained records. For images, choose **Hide shelved only** (new default), **Show all** or **Hide all**. Upgrades preserve your previous preference.

### Settings and upgrade

- The narrower settings window has a language menu and inline history and shelf limits. Zero removes the history count limit. Return or leaving the field saves, Esc cancels. The shelf remembers its fixed count when switching to adaptive sizing. Removal and cleanup controls reflect the current contents.
- Accessibility, Screen Recording and Finder extension status refresh automatically. Pending access is shown separately. The settings window no longer covers Sparkle update prompts. **Search clipboard…** focuses the current search. Duplicate screenshot and import controls have been removed.
- Customize all four shortcuts in Settings. Defaults are ⌘⇧V for history, ⌃⌥T for the shelf, ⌃⌥S for screenshots and ⌃⌥O for screen text.
- **Build 30 requires Apple Silicon and macOS 26.0 or later.** Save edits and back up your data before updating. Quit the previous app before replacing it in Applications. Existing production SQLite history, shelf data and preferences carry over. Trial data stays separate. This release uses the same Apple Development certificate as 1.5.0 and has not been notarized with Developer ID.

[English guide](https://github.com/flow2dream/pastes/blob/v1.5.1/README.md) · [Full comparison](https://github.com/flow2dream/pastes/compare/v1.5.0...v1.5.1)

</details>

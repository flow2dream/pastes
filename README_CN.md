# <img src="assets/AppIcon.iconset/icon_128x128.png" width="48" alt="" /> Pastes · Rust 版

[English](README.md) · [实现与测试](docs/RUST.md) · [1.5.0 更新说明](docs/RELEASE-v1.5.0.md) · [下载安装包](https://github.com/flow2dream/pastes/releases/latest)

Pastes 常驻 macOS 菜单栏。可以搜索、固定和再次粘贴文字、富文本、图片，以及从访达复制的文件、文件夹和视频。图片和视频还可以挂在屏幕顶部。按快捷键框选截图，在原图上标注，选择复制、保存或悬浮参考。

Rust 重写以 [v1.2.1](https://github.com/flow2dream/pastes/tree/10532c9f915acd7b7663db7f921d814bab05d9b1) 为基线。应用代码使用 Rust 2024，通过 objc2 调用 AppKit、ScreenCaptureKit、AVKit、AVFoundation 等系统框架。存储使用系统 SQLite 和本地媒体目录。构建和打包使用 Cargo、Make 与 macOS 命令行工具。

**[下载正式版 Pastes 1.5.0（构建 17）](https://github.com/flow2dream/pastes/releases/download/v1.5.0/Pastes-1.5.0-arm64.dmg)** · Apple Silicon · macOS 26.0 及以上 · [SHA256SUMS](https://github.com/flow2dream/pastes/releases/download/v1.5.0/SHA256SUMS)

**访达文件历史**支持文件、文件夹和视频。一次复制多个项目会生成一条记录。搜索任意成员可找到整组，单击后按原顺序粘贴。下方是试用版使用示例文件生成的预览。

<img src="docs/images/pastes-files.png" width="400" alt="按类别显示文件夹、视频、PDF、多选、音频和压缩包" />

[查看视频搜索结果](docs/images/pastes-files-search.png) · [查看文字和链接](docs/images/pastes-history.png)

**希望完全遮住后方的文档时**，点历史面板右上角的设置图标，打开「实色面板」。开关只影响 Pastes 的历史和设置窗口，默认关闭。若 macOS 已启用「降低透明度」或「增强对比度」，面板自动采用实色并显示「跟随系统」。

[浅色界面与设置](docs/images/pastes-white.png) · [四条记录与授权入口](docs/images/pastes-four.png) · [深色模式](docs/images/pastes-dark.png)

## 安装与升级

1. 先保存临时截图和未提交的编辑，通过菜单栏的 Pastes 图标退出旧版。打开下载的 DMG，将 `Pastes.app` 拖入「应用程序」，再从那里启动。
2. 从 1.2.1、1.3.0 或 1.3.1 正式版升级会沿用原来的 SQLite 历史和图片架目录。建议先[备份数据](#数据与升级)。试用版与正式版使用独立的数据目录。
3. 单击菜单栏的鸭头图标打开历史，右键可截图、打开图片架、导入文件、进入设置或退出。应用没有 Dock 图标。

应用沿用 1.3.1 的 Apple Development 证书签名，尚未做 Developer ID 公证。将校验文件和 DMG 放在同一目录，运行 `shasum -a 256 --check SHA256SUMS` 核对下载。

**升级到 1.5.0** 请从 [GitHub Release](https://github.com/flow2dream/pastes/releases/tag/v1.5.0) 下载安装包。「设置 → 关于 → 检查更新」只显示 [Sparkle 更新源](appcast.xml) 中已签署的版本。若应用内未显示新版，请使用上面的 DMG 手动升级。试用版和调试版关闭了更新检查。

### 正式版和试用版

[从源码构建](#从源码构建)时，`make run` 会打开独立的 **Pastes Rust 1.5.1.app**。下表列出两者的默认快捷键和应用标识。

| 功能 | Pastes Rust 试用版 | Pastes 正式版 |
| --- | --- | --- |
| 剪贴板历史 | ⌘⌥⇧V | ⌘⇧V |
| 顶部图片架 | ⌃⌥⇧T | ⌃⌥T |
| 框选截图 | ⌃⌥⇧S | ⌃⌥S |
| 应用标识 | `com.pastes.app.pastes.rust.trial.1.5.1` | `com.pastes.app.pastes` |
| 偏好域 | `com.pastes.app.pastes.rust` | `com.pastes.app.pastes` |
| 数据目录 | `com.pastes.app.pastes.dev` | `com.pastes.app.pastes` |
| 更新检查 | 关闭 | Sparkle 2.10.1 |

两个版本共用 macOS 的系统剪贴板。**Pastes Rust 会沿用旧 Pastes Dev 的历史与图片架**，在缺少本地偏好时读取旧版设置。请先保存编辑，退出旧开发版，并备份已有数据。正式版历史独立。

### 开启单击粘贴

1. 在历史面板底部点「启用自动粘贴」，在「系统设置 → 隐私与安全性 → 辅助功能」中允许 **Pastes**（试用版为 **Pastes Rust 1.5.1**）。也可以右键点菜单栏的 Pastes 图标打开「设置 → 通用」，点「自动粘贴」卡片。点「在访达中显示」可以定位当前运行的应用。
2. 若 macOS 提示需要重新打开，请从菜单栏退出并打开同一份应用。确认「自动粘贴」卡片显示「已允许」。试用版沿用之前的试用历史、图片架和偏好设置。不同应用标识需要分别授权。
3. 将光标放在一段文字中间，点菜单栏的 Pastes 图标打开历史，再单击一条记录。内容会插入光标处。如果有选中文字，就会替换选区。

截图单独使用「录屏与系统录音」权限。需要截图时，在「设置 → 通用」点「截图权限 → 请求授权」，允许同一版本。单击粘贴只需要辅助功能权限。

![缺少辅助功能权限时，历史面板底部提供启用入口](docs/images/pastes-history-permission.png)

旧版 Pastes Dev 的 Debug 和 Release 曾共用一个标识。当前调试版名称为 **Pastes Rust Debug**，标识及数据目录为 `com.pastes.app.pastes.rust.debug`。调试版和试用版不共享授权。临时签名的应用重新编译后仍可能需要重新授权。

## 操作说明

### 历史与粘贴

- 点菜单栏的 Pastes 图标，直接单击记录即可粘贴。要搜索，点搜索框，或按 ⌘⇧V（试用版用 ⌘⌥⇧V）后直接输入关键词。回车粘贴第一个结果。右键菜单里的「复制」只写剪贴板，还可选择固定和删除。
- 固定面板可以连续点选。等待粘贴时，若你切换应用、点击别处或复制了新内容，原请求会取消。缺少辅助功能权限时，记录仍会复制，面板底部显示授权入口。
- 点击窗口顶部图钉可以保持面板打开。底部垃圾桶清除未固定记录。历史上限默认 20，填 0 可取消限制。固定项计入总数，但不会因超限被移除。
- 支持 RTF 和 Finder 复制的图片文件。会跳过来源标记为私密、临时、自动生成或 1Password 的内容。没有这些标记的敏感信息仍可能被记录。

### 复制文件和文件夹

1. 在访达选中文档、视频、音频、压缩包、文件夹或混合的多个项目，按 ⌘C。
2. 打开目标文件夹或能接收附件的应用。用菜单栏或快捷键打开 Pastes，按文件名、扩展名、路径或「视频」「文件夹」等类型搜索。
3. 单击记录即可粘贴。多选记录会显示数量。即使搜索只显示其中一个文件名，也会粘贴整组。右键可只复制、复制路径或在访达中显示原件。

文件记录在本机保存原路径、类型和复制时的大小，粘贴时取该路径下的当前内容。Pastes 不遍历文件夹，也不会为视频另存一份副本。固定记录不会备份原件。若有项目移走、删除或无法访问，Pastes 会停止整组粘贴并提示重新复制。删除记录不影响原文件。

单独复制一张可解码的图片仍沿用图片历史和图片架的设置。一次复制多张图片或混合选择时保留文件形式。纯文本输入框可用右键「复制路径」，多项路径分行列出。应用内的视频片段若没有提供本地文件地址，需先导出为文件。

### 顶部图片架

![顶部图片架](docs/images/pastes-shelf.png)

在「设置 → 图片架」启用顶部图片架。顶部停留不会触发展开。使用快捷键或菜单显示，通过导入文件、拖放、复制图片和截图添加内容。Finder 服务 **Add to Pastes Rust 1.5.1 Capture Shelf** 或 **Add to Pastes Capture Shelf** 导入的项目会固定。服务的显示和启用由 macOS 管理。

- 悬停图片约半秒显示预览，单击复制，双击在默认应用中打开，长按进入编辑。右键可以悬浮、编辑、导出、固定，或按实际排列移除左侧、右侧的一组项目。批量移除包含固定项，⌘Z 可整组撤销。选中卡片后按 Delete 删除，Esc 收起。
- 从架上拖出的是临时副本。Finder 把它移走或放入废纸篓后，架上条目会隐藏。普通复制和导出不会修改外部原始文件。主动清理已移除文件后无法撤销，剪贴板历史仍会保留。
- 数量默认 20，指定数量时固定项不占额度。自适应按当前屏幕宽度计算一排的容量，固定项也占位置，固定项过多时仍可滚动查看。隐藏历史中的图片只影响列表展示。
- 可选的系统截图目录监听只处理启用后新建、具有 macOS 截图标记、连续两次检查无变化的图片。不会接管系统快捷键或改变截图保存位置。旧版接管恢复记录仅用于恢复仍属于 Pastes 的设置。

### 截图、标注和悬浮参考

![标注浮动工具栏、线宽与配色](docs/images/pastes-annotation-editor.png)

[查看示例导出的 PNG](docs/images/pastes-annotated.png) · [查看悬浮缩放提示](docs/images/pastes-floating.png)

框选前冻结各个显示器。选区限制在起始显示器，拖动八个控制点或选区内部调整，空格选择当前屏幕，Esc 或右键取消。提供选择、矩形、椭圆、箭头、画笔、文字、颜色及线宽。支持删除、⌘Z 撤销和 ⇧⌘Z 重做。导出使用原始像素，不包含遮罩或选中框。

| 完成方式 | 剪贴板 | 历史和图片架 | 其他结果 |
| --- | --- | --- | --- |
| 回车或 ⌘C | 写入图片 | 各增加一项 | 从选区位置挂入 |
| ⌘S | 不变 | 不变 | 保存 PNG，取消时保留编辑状态 |
| 固定到屏幕 | 不变 | 暂不写入 | 打开悬浮窗，关闭挂回时再保存 |

悬浮图可以拖动。单击选中后用触控板双指捏合，支持以指针为中心缩放，最高 400%。普通滚轮和双指平移不缩放。右键可复制、编辑、关闭挂回或销毁。从架上取下的图片在悬浮期间不占架上位置，关闭时保留原条目标识。保存失败会保留悬浮窗供重试。退出前请先保存临时截图和未提交的编辑。

编辑架上的图片时，⌘S 以新文件更新媒体库条目并保留固定状态。⇧⌘S 保存到指定位置并创建独立条目。导入时的外部文件不受影响。视频支持播放、悬浮播放和 AVKit 裁剪为副本。内置捕获范围为静态截图。

### 设置与权限

在顶部选择「通用、图片架、快捷键、关于」，或在设置窗口内按 ⌘1 至 ⌘4 切换。通用页可查看两项授权，调整历史上限和语言。图片架页管理收集来源与保留数量。快捷键页可以逐行录制，切换到其他分区时结束录制。关于页显示版本和项目主页。

<img src="docs/images/pastes-settings.png" width="488" alt="通用设置，示例中的两项权限均已允许" />

- 在设置中切换中文或英文，修改数量限制和三个全局快捷键。支持带修饰键的组合及 F1–F20。Esc 取消录入，冲突时保留原有设置。⌘W 关闭设置。
- 自动粘贴需要系统事件发布权限。辅助功能已授权且前台应用提供可信图像边界时，可以显示外部图片的来源动画。无法定位时使用淡入。
- ScreenCaptureKit 截图需要在「系统设置 → 隐私与安全性」允许屏幕录制。目录监听可能需要文件访问权限。开发版和正式版需分别授权，重新签名后系统可能要求再次授权。
- 开机启动由系统登录项管理。等待批准时可打开系统设置或撤回请求。正式版会检查 GitHub 上的更新源，安装更新需用户确认。开发版不内嵌 Sparkle。

## 数据与升级

应用数据位于 `~/Library/Application Support/<上表中的数据目录>/`。`clipboard.sqlite` 保存历史，`CaptureLibrary/library.json` 和同目录下的媒体文件组成图片架。无账户或云同步，数据库和图片没有应用层加密。请按需启用 FileVault 并保管好备份。

1. 先退出同一版本的所有 Pastes 进程，完整备份对应目录，包括可能存在的 SQLite 辅助文件。偏好和系统授权不在此备份中。
2. 先用开发版验证日常操作。计划沿用正式历史时，退出旧版后再打开同一标识的正式构建。正式构建会直接读写原目录，保留数量设置可能立即生效。
3. 如需恢复，退出应用再还原整份备份。已用 v1.2.1 的存储代码和临时样本做过双向兼容测试。早于 1.1 的 SwiftData 数据不自动迁移。

媒体清单损坏时会提示问题并停止写入图片架，剪贴板历史可以继续使用。请先保留原文件。数据库无法打开时应用会报告错误并退出，不会自动重置。

## 从源码构建

在此源码目录执行。需要 Rust/Cargo 1.90 或更新的稳定版本、macOS 26 或更新的 SDK 和 Apple Command Line Tools。首次下载依赖需要联网。Rust 可按 [rustup](https://rustup.rs/) 说明安装。

```bash
make check
make test
make run
```

| 命令 | 结果 |
| --- | --- |
| `make build` | `build/Debug/Pastes Rust Debug.app` |
| `make run` | 构建并打开 Pastes Rust 试用版 |
| `make run-debug` | 打开独立的 Pastes Rust Debug 调试版 |
| `make permissions` | 检查现有试用包的实际授权，不重新构建、不请求权限、不进行粘贴或截图 |
| `make release` | 优化的 `build/Release/Pastes Rust 1.5.1.app` |
| `make distribution` | `build/Distribution/Pastes.app`，下载并校验锁定的 Sparkle 压缩包 |
| `make package-dev` | 压缩开发版应用，解压后验证签名，附带 SHA-256 文件 |
| `make package` | `build/releases/v1.5.1/Pastes-1.5.1-arm64.dmg` 及 `SHA256SUMS` |
| `make check` | Rust 格式和 Clippy 严格检查 |
| `make test` | Rust 测试、应用签名和原生隔离测试，需要可用的图形会话 |

`make run` 不会强制退出正在运行的开发版。更新二进制后，请先退出旧进程再打开。

`make test-core` 单独运行 Rust 测试，`make test-native` 验证打包后的开发版。测试使用独立剪贴板、临时目录、合成图片和视频。不会向其他应用发送按键、录制桌面或请求系统授权。实际授权和手势检查见[人工验收清单](docs/RUST.md)。

构建默认使用 ad hoc 签名。可通过 `PASTES_SIGN_IDENTITY` 或本地忽略文件 `.pastes-signing-identity` 指定已有证书的 40 位 SHA-1 指纹。打包不会公证、上传或更新发布源。已用项目发布密钥签名并填好本地更新源后，可运行离线验证工具。

```bash
cargo run --locked --example validate-update -- appcast.xml path/to/Pastes.dmg
```

该工具检查文件长度、可信公钥和 Ed25519 签名，然后只读挂载并检查应用签名、标识、版本和最低系统要求。未签署更新的本地试用包不能用作线上更新。

## 许可

保留 [Pastes MIT 许可](LICENSE) 和 [Tendedero、Sparkle 致谢](THIRD_PARTY_NOTICES.md)。另见 [Rust 依赖许可](docs/DEPENDENCY_LICENSES.txt)。

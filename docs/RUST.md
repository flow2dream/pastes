# Rust 重写说明与验收记录

[中文操作说明](../README_CN.md) · [English](../README.md)

## 基线和范围

对应原仓库 [v1.2.1](https://github.com/flow2dream/pastes/tree/10532c9f915acd7b7663db7f921d814bab05d9b1)。应用实现、界面绘制、事件分发、存储、自动测试和更新包校验工具均为 Rust。系统框架由 objc2 和少量 C ABI 绑定调用。保留项目图标、MIT 许可、已发布的 appcast 和旧版本发行说明。源码树不包含 Swift 源文件、SwiftPM 清单、Xcode 工程、WebView 或跨平台运行时。构建脚本使用 Bash 和苹果提供的打包工具。正式配置会下载校验过的 Sparkle 二进制框架。

应用面向 macOS 26+。本地版本为 1.3.3，构建号 10，用来区别上游 1.2.1（6），无需依赖上游发布。历史文档中的版本与测试记录仅对应当时的版本。

## 代码导航

| 路径 | 责任和边界 |
| --- | --- |
| [src/history.rs](../src/history.rs) | 使用系统 SQLite，读取列表时只取摘要，粘贴和缩略图按需取二进制内容。每次事务在提交前校验完整摘要。 |
| [src/library.rs](../src/library.rs) · [src/storage.rs](../src/storage.rs) | 管理媒体副本、固定顺序、保留上限、悬浮取下、分组撤销和跨存储提交。单个后台线程串行写入，退出时排空已接受的任务。 |
| [src/policy.rs](../src/policy.rs) · [src/watcher.rs](../src/watcher.rs) | 处理隐私类型、剪贴板 changeCount、焦点、快捷键冲突、目录变化和文件稳定性。 |
| [src/geometry.rs](../src/geometry.rs) · [src/annotation.rs](../src/annotation.rs) | 处理多屏坐标、物理像素裁剪、图片架布局、指针缩放、标注命中和撤销。 |
| [src/mac/runtime.rs](../src/mac/runtime.rs) · [src/mac/app.rs](../src/mac/app.rs) | AppKit 生命周期、菜单栏、服务、定时器与后台任务回调。防止模态面板或菜单跟踪期间重入可变状态。 |
| [src/mac/ui.rs](../src/mac/ui.rs) · [src/mac/draw.rs](../src/mac/draw.rs) · [src/mac/panels.rs](../src/mac/panels.rs) | 原生 NSPanel 和 NSView、玻璃背景、文本输入、图标、绘制、历史和设置。历史筛选缓存行索引，滚动只绘制可见记录。 |
| [src/mac/paste.rs](../src/mac/paste.rs) · [src/mac/board.rs](../src/mac/board.rs) · [src/mac/source.rs](../src/mac/source.rs) · [src/mac/hotkeys.rs](../src/mac/hotkeys.rs) | 原生剪贴板、文件和 RTF、粘贴到目标进程、图像来源位置、HIToolbox 快捷键。 |
| [src/mac/shelf.rs](../src/mac/shelf.rs) · [src/mac/floating.rs](../src/mac/floating.rs) | 顶部图片架、拖入拖出、悬停预览、飞入动画、图片悬浮和缩放。 |
| [src/mac/capture.rs](../src/mac/capture.rs) · [src/mac/editor.rs](../src/mac/editor.rs) · [src/mac/movie.rs](../src/mac/movie.rs) | 通过 ScreenCaptureKit 获取显示器帧，按原始像素渲染标注，使用 AVKit 播放和 AVFoundation 导出裁剪副本。 |
| [src/mac/system.rs](../src/mac/system.rs) · [examples/validate-update.rs](../examples/validate-update.rs) | 偏好、旧截图目录恢复、登录项、系统面板、Sparkle 和离线更新签名验证。 |

## 1.3.3 玻璃界面

- [玻璃层](../src/mac/glass.rs)使用 AppKit 的 `NSGlassEffectView`，面板边框和每块胶囊单独渲染。历史与[设置](../src/mac/panels/settings.rs)为可见项复用视图，滚动时裁剪越界部分。关闭透明度或增强对比度时隐藏玻璃层，保留实色卡片和开关状态图标。玻璃合成不调用截屏接口。
- 搜索保持原生输入框。玻璃和内容位于同一宿主视图，内容层接收手势、键盘和鼠标操作。点搜索框的图标或周围空白也可输入，点记录仍然走原焦点粘贴流程。设置把两项授权、框选截图和「在访达中显示」放在顶部。
- 标注、悬浮参考的原图与交互控件分层。选区、边框、阴影、颜色和线宽控件只出现在编辑器内。[示例界面](images/pastes-annotation-editor.png)和[导出 PNG](images/pastes-annotated.png)使用同一张合成图。AVKit 继续提供播放和裁剪控件，菜单、文件选择、确认和输入对话框沿用系统交互。
- 试用版应用标识为 `com.pastes.app.pastes.rust.trial.1.3.3`，使用旧版偏好域和数据目录。首次切换需分别允许辅助功能和屏幕录制，不必删除旧版授权。先保存临时截图，再从菜单栏锤子退出旧版。

## 1.3.2 单击粘贴

- 点菜单栏打开历史时，原应用保留键盘焦点。快捷键打开历史会聚焦搜索框，键入后按回车即可粘贴第一条。列表视图明确拒绝在单击时接管键盘。选择记录后，未固定的历史窗口关闭，固定且正在搜索的窗口释放键盘后继续显示。
- 点击时记住目标应用。取出记录后，先验证请求仍然有效，再写入剪贴板。释放搜索框后，从下一个事件循环开始检查目标进程、修饰键、键盘焦点与剪贴板版本，等待上限为 800 毫秒。只向已确认的目标进程发送一组 ⌘V。应用切换、外部点击、换桌面、更新剪贴板或新的选择会取消过期请求。右键「复制」只写剪贴板。
- 试用版名称和标识带有版本号，避免临时签名不同的应用在隐私设置里同名。1.3.2 沿用 1.3.1 的偏好域和 1.3.0 的数据目录。发现另一个试用版时，在打开历史前提示先退出旧版。截图与粘贴分别授权。
- 实际投递的目标由 macOS 的前台应用和该应用的当前输入焦点决定。Pastes 不读取目标应用的输入内容。系统事件投递没有返回插入结果，目标程序若禁用粘贴，Pastes 不会重复发送。

## 1.3.1 权限修复

1.3.0 的 Debug 和 Release 两个应用都叫 Pastes Dev，使用相同标识。临时签名按代码哈希区分构建，所以系统设置里同名的两项许可可能指向不同的二进制文件。1.3.1 将试用版和调试版的名称、标识、Finder 服务和偏好域分开。试用版保留过去的开发版历史，调试版单独存储。

[权限模块](../src/mac/access.rs)分别使用 `CGPreflightPostEventAccess` 和 `CGPreflightScreenCaptureAccess`，设置只在打开时和可见时刷新。试用版只有在用户点「请求授权」或「启用自动粘贴」等明确操作后才请求相应授权。辅助功能查询权限不代替发送事件权限。「在访达中显示」选中当前进程自身的应用包。

[授权检查脚本](../scripts/check-permissions.sh)通过 LaunchServices 在指定应用包中执行只读检查，同时验证返回的绝对路径和应用标识。使用 `make permissions` 检查已构建的试用版，也可以执行以下命令。

```sh
./scripts/check-permissions.sh 'build/Release/Pastes Rust 1.3.3.app'
./scripts/check-permissions.sh 'build/Debug/Pastes Rust Debug.app'
```

输出中的 `automaticPaste` 和 `screenCapture` 是系统对这个构建返回的权限状态。命令不注册快捷键、不读取历史或通用剪贴板、不申请授权、不发送按键，也不生成屏幕图像。首次授权请通过应用设置完成。脚本拒绝启动没有该参数的旧构建。

## 开发诊断

仅 `make build` 生成的 Debug 开发构建在正常启动时读取这些变量。`--self-test` 和 `--integration-test` 会忽略它们。优化的开发版和正式版也会忽略它们。

| 环境变量 | 用途 |
| --- | --- |
| `PASTES_DEBUG_PASTE=1` | 默认固定历史面板，将复制和粘贴事件以 JSON 行写入标准输出。记录时间、事件类型、进程标识和剪贴板版本，不写正文、路径或图片。 |
| `PASTES_DEBUG_PASTEBOARD` | 开启上项后指定以 `com.pastes.paste-debug.` 开头的独立剪贴板，后缀不能为空，仅接受 ASCII 字母、数字、点、短横线和下划线，总长最多 255 字节。名称无效会停止启动。使用独立剪贴板时仅复制，防止把系统剪贴板里的无关内容粘贴出去。省略时使用系统剪贴板。 |
| `PASTES_DEBUG_DATA_DIRECTORY` | 开启粘贴调试后指定历史与图片架的根目录。省略时仍用开发版默认目录。偏好域、快捷键和授权行为不受这个路径影响。 |
| `PASTES_ZOOM_TRACE=1` | 菜单栏右键菜单中显示「缩放实时日志」。打开时最多保留最近 1000 条手势的时间、窗口编号、缩放增量、倍率和处理结果。可滚动、清空或手动复制。关闭停止采样。 |

## 数据兼容与故障处理

- 继续使用 `clipboard_items` 表。保留 UUID、Unix 秒、固定标记、图片和富文本的 BLOB，以及 NULL 和空 BLOB 的差异。媒体清单保留 `historyID`、`isHidden`、`isPinned` 与 Apple 参考日期秒数。
- 写入关联图片时启动 SQLite 事务，先写入 `.pastes-operation.json`，再写图片文件和原子替换后的清单。SQLite 内的 `pastes_last_media` 保存最后一次协调提交的标记。下次启动根据标记选择提交前或提交后的清单。如果另有修改，保留原文件并报错。
- 回滚时仅回收本次操作创建、内容摘要匹配且先前未被引用的图片。清理隐藏媒体时，`.pastes-purge.json` 记录清理前的清单。清单未提交就中断会保留文件。提交后中断会在下次打开时继续清理。遇到不匹配的清单会停止处理并保留文件。
- 两个 Rust 进程不能同时写入同一目录。旧 Swift 版不会遵守 Rust 写锁，升级前必须退出旧进程。历史和图片架是独立保留的副本。编辑覆盖会切换到新媒体文件，旧文件可能仍在库中，清理隐藏条目不负责回收所有旧修订。备份时复制完整数据目录。
- 媒体清单损坏时应用保留原文件并继续提供历史。历史数据库损坏时停止启动。自动化测试未使用实际用户历史。兼容性验证覆盖正常样本，不能替代备份。
- 只在接收图像且系统已授权时向辅助功能接口询问图像角色和边界。保留最近一次右键位置的时间窗口为 8 秒。没有全局按键内容记录。辅助功能来源不可用时使用淡入。全屏截图只在内存中处理。

## 已执行验证

本机为 Apple Silicon，macOS 27.2.1，SDK 27.2，Rust 1.97.1。部署目标通过 Mach-O 元数据检查为 26.0。没有在 macOS 26 的实体机器复测。

| 验证 | 范围 |
| --- | --- |
| `make check` | rustfmt 与 Clippy，覆盖全部 Cargo 目标，警告视为错误。 |
| `make test-core` | 共 47 项，含 25 项[交互规则](../tests/interaction.rs)、20 项[持久化和故障注入](../tests/persistence.rs)、2 项[离线校验](../examples/validate-update.rs)。 |
| `make test-native` | 真实 AppKit 事件循环、状态栏、隐藏窗口的合成鼠标及键盘事件、辅助功能按钮动作、捏合识别器与悬浮窗选择、Finder 服务回调、命名剪贴板、后台存储、临时库清理。 |
| `--self-test` | 中英文、深浅色、1 万条合成历史、缩略图、Carbon 快捷键事件解析、异步复制取消、1× 和 2× 合成显示器图像跨线程传递与裁剪、标注、另存、悬浮图编辑、销毁、失败重试和挂回。原生视频测试使用 [64×64 的合成 H.264 视频](../tests/fixtures/fade.mov)，检验解码、缩略图、重复导入、播放器创建和一秒裁剪。 |
| 双向兼容性 | 单独用原版的 ClipboardStore 和 CaptureLibrary 写入临时库，Rust 读取、修改并增加内容，再由原版读取。验证含 NUL 的中文、UUID、空富文本、图片字节、时间、固定状态和媒体关联。原版代码只在对照测试中使用。 |
| 发布工具 | 使用上游官方 1.2.1 DMG 验证 appcast、Ed25519、应用签名与版本。改动一个字节的测试副本在挂载前被拒绝。新构建使用 ad hoc 签名。正式配置的自测只加载 Sparkle 并检查目标方法，不触发在线升级。 |
| 1.3.1 试用版 | 使用 LaunchServices 分别验证两个应用的预检身份。模拟两项权限的四种组合，并验证在内存中构造的 ⌘V 按键对。未实际投递按键。 |
| 1.3.2 单击粘贴 | 原生事件循环内用隐藏面板的鼠标按下和抬起触发历史查找，生成的 ⌘V 交由私有菜单解析，用独立剪贴板向 NSTextView 中间插入文字。验证回车替换选区、只复制及点击别处取消。另在有投递权限的本地测试环境用两个独立进程验证按下和松开送达及光标插入，接收者仅为测试子进程。该检查不代表新版应用已经获准向用户的应用粘贴。 |
| 1.3.3 玻璃界面 | 生成并检查 29 张离屏图，包括深浅色、实色回退、空状态、滚动、拖入、编辑器保存中和双播放器布局。验证小窗口下中英文操作区、原生视图命中、滑杆 1 至 40 像素、选中框与界面不进入导出图，并重跑单击粘贴事件测试。 |
| 交付包 | 1.3.3 从源码 ZIP 解压构建，检查试用版 ZIP 解压后签名、标识、版本、架构及原生自测。此前只读挂载的正式版 DMG 对应 1.3.0。 |

离屏自测不会采集桌面，因此无法在 PNG 中显示窗口后的实时玻璃效果。文档截图是另用受控样例进程将同一版界面置于合成背景前，只采集该进程自己的窗口。浅色、深色、彩色和密集图案背景均做了对照。示例中的授权状态不代表本机实际授权。

在测试进程回读自己写入的命名剪贴板文件网址时，本机 macOS 会输出 `sandbox_extension_consume failed: 1 (Operation not permitted)`。随后能读出完整文件，Finder 服务测试两次导入同一内容后只有一个固定条目。实际 Finder 进程到应用的系统服务路由需在用户会话中确认。

复现本地验收时，从源码根目录运行以下命令。`--self-test` 会将合成 PNG 写入指定目录，请使用空目录。

```sh
make check
make test
make package-dev
make package
./scripts/test-native.sh 'build/Release/Pastes Rust 1.3.3.app'
./scripts/test-native.sh build/Distribution/Pastes.app
'build/Release/Pastes Rust 1.3.3.app/Contents/MacOS/pastes' --self-test "$(mktemp -d)"
```

## 仍需人工验收

这些检查需要真实目标应用、用户授权、系统面板或物理设备。没有在交付过程中替用户更改授权或登录项。

1. **自动粘贴**。在测试文档中输入「甲乙」，将光标放在中间。验证未授权时底部有启用入口，授权后单击记录仅插入一次。分别用菜单栏和快捷键打开，检查搜索后回车替换选区、固定面板连续单击、右键只复制、带样式的 RTF 和图片。测试切换前台应用和快速更新剪贴板时不会粘贴旧内容。中文输入法选词时回车应先提交候选词。
2. **全局快捷键与窗口**。分别在普通、全屏和不同桌面测试三个快捷键、冲突提示、Esc 取消、历史面板固定和切换桌面收起。确认其他应用的按键不受影响。
3. **截图**。授权后在真实双屏、不同缩放比例下测试框选、移动、八个调整点、标注、另存取消和输出像素。换屏或断开显示器时应安全关闭选区。
4. **悬浮与文件**。实测触控板捏合、选中和取消、右键关闭、编辑挂回、Finder 复制及移动、拖到废纸篓、登录服务和截图目录授权。
5. **视频与发布**。检查真实媒体文件播放与 AVKit 裁剪手柄。对外发布前单独完成 Developer ID 签名及公证、Sparkle 更新签名、版本策略、灰度更新和回滚演练。

## 可见差异

界面由 Rust 绘制，保留原生输入框和系统面板。控件布局、图标、动效、个别系统报错语言与旧版有差别。保留粘贴调试和缩放追踪的环境变量，日志字段与旧版有差别。缩放日志在内存中限量保存，可以手动复制，不会自动向临时目录写入日志文件。未承诺所有自绘控件都已通过 VoiceOver 或纯键盘导航验收。

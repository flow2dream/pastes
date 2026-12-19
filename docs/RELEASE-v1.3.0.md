# Pastes 1.3.0

**Rust 源码版 · 构建 14 · macOS 26.0 及以上**

## 从 1.2.1 升级

- 使用 Rust 和原生 AppKit 重写菜单栏应用。保留 SQLite 历史与图片架文件格式。试用版和正式版使用独立目录，切换前请退出旧进程并备份对应的数据目录。
- 历史按固定项和最近复制分组。单击记录粘贴到原输入位置，回车粘贴第一条搜索结果。切换目标应用或更新剪贴板会取消尚未执行的粘贴。
- 历史面板随结果数量调整高度。历史和设置共用磨砂背景，可选实色。面板边框与玻璃沿同一条圆弧裁剪，白色背景上也能保持干净的边缘。
- 支持图片架、区域截图、标注、悬浮参考、视频播放与裁剪。设置分别显示自动粘贴和截图的授权状态。

## 构建与分发

按[构建说明](../README_CN.md#从源码构建)运行 `make run` 即可试用。自动粘贴需要辅助功能许可，截图需要屏幕录制许可。仅在使用对应功能时授权。

本标签提供源码。现有的 [1.2.1 安装包](https://github.com/flow2dream/pastes/releases/tag/v1.2.1) 和 Sparkle 更新源保持原样。内部试用构建使用过构建号 7 至 13。

## English

Pastes 1.3.0 (build 14) brings the menu bar app to Rust and native AppKit. It preserves the SQLite and capture library formats. The history panel adapts to its results, pastes into the original input and shares an optional opaque appearance with Settings. The shelf, screenshot editor, floating images and video tools are included.

This tag provides source for macOS 26 or later. Follow the [build instructions](../README.md#build-and-test) to try it. The trial keeps its data separate from the production app. Existing Sparkle installations continue to use the previous update feed.

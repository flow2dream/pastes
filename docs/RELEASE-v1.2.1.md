# Pastes 1.2.1

## 修复

- 右键悬浮图的菜单不再激活应用。之前打开「关闭」会把 Mission Control 切回 Pastes 上次成为前台时所在的桌面。
- 单击图片做捏合缩放时，仍会照旧抢焦点。关闭之后，图片从当前位置挂回图片架。

## 安装

- 下载 `Pastes-1.2.1-arm64.dmg`，将 `Pastes.app` 拖入「应用程序」。更新前先退出旧进程。
- 要求 **Apple Silicon、macOS 26.0 或更高版本**。安装包使用开发证书签名，**尚未进行 Developer ID 公证**。
- 从 1.2.0 升级继续使用同一 SQLite 数据目录，不会重置现有历史和固定记录。

本版构建号为 **6**。

## English

Right-clicking a pinned floating image no longer activates the app, so choosing Close does not switch Mission Control back to the desktop where Pastes was last frontmost. Clicking the image still takes focus for pinch zoom, and Close still returns the image to the shelf.

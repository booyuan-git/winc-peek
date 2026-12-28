# Winc Peek

[English](README.md) | [简体中文](README.zh-CN.md)

基于 [Winc](https://github.com/DEEIX-AI/Winc) 的轻量级 Windows 空格快速预览工具。通过 git submodule 锁定 Winc 稳定 tag（`vendor/Winc`），并在构建时应用极小的 `--preview` 无状态补丁。

## 特性

- **无状态快速预览（`winc.exe --preview`）**：不恢复/保存会话、不记入最近打开、不加载插件、不备份；按 `Esc` 或再按一次 `空格` 立即关闭。
- **兼容 Windows 11 多标签资源管理器**：通过 `ShellTabWindowClass` 与 `IShellBrowser::GetWindow()` 精准识别当前激活标签页。
- **不污染剪贴板**：通过 COM `IShellWindows` 直接读取选中文件路径。
- **原生 Win32 设置界面**（随系统语言自动切换中/英文）：
  - 启用/暂停空格预览，分别开关资源管理器与桌面
  - 文件类型过滤（Markdown、代码与配置、文本与数据、图片与 SVG、PDF、Office/EPUB/ZIP、全部文件、自定义扩展名）
  - 开机自动启动（`HKCU\...\Run\WincPeek`）
  - 注册到 Windows 开始菜单与 `App Paths`
- **系统托盘图标**：内置专属 Fluent 风格 Winc Peek 图标（同时用于 exe、托盘、设置窗口与开始菜单），双击打开设置，右键打开快捷菜单。
- **单实例**：后台运行时再次启动 `winc-peek.exe` 会直接拉起设置界面。

## 使用方法

1. 从 GitHub Actions 最新构建产物下载 `winc-peek-windows-x64` 并解压到同一目录。
2. 双击运行 `winc-peek.exe`。
3. 在文件资源管理器或桌面选中文件，按 `空格` 预览；再按 `空格` 或 `Esc` 关闭。

## 仓库结构

- `src/`：独立的 `winc-peek` 源码（零依赖 Winc 内部 crate）。
- `vendor/Winc`：上游 `DEEIX-AI/Winc` 稳定 tag（`v0.4.0`）submodule。
- `patches/0001-preview-mode.patch`：为 Winc 添加 `--preview` 模式的极小补丁。

## 许可协议

GPL-3.0-or-later（与 [Winc](https://github.com/DEEIX-AI/Winc) 保持一致）。作者：booyuan。

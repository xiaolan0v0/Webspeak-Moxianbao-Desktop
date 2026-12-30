# Webspeak-魔仙堡-Desktop

魔仙堡语音的 Windows 桌面客户端，基于 Tauri 2、Rust 和 WebView2。
主窗口直接加载[魔仙堡站点](https://ts.xiaolan0v0.online/)，通话、点歌、一起看和音效板继续使用站点现有功能。

## 开发预览

- 启动后在网页中输入昵称，按需授权麦克风并加入频道。应用不会替你自动入会。
- 再次启动会唤回已有窗口。单击托盘图标也可以恢复窗口。
- 想在后台通话时，右键托盘图标，选择「隐藏到托盘」。隐藏窗口不会主动断开语音，麦克风可能仍在使用。
- 关闭主窗口或选择「退出魔仙堡」可结束程序。

应用使用独立的 WebView2 数据目录。浏览器中保存的个人音效和授权状态不会自动迁移。
当前版本只允许主窗口导航至魔仙堡 HTTPS 站点，阻止新窗口，不向远程网页授予桌面命令权限。

## 在 GitHub 构建

在 [Actions → Windows EXE](https://github.com/xiaolan0v0/Webspeak-Moxianbao-Desktop/actions/workflows/windows.yml) 选择 **Run workflow**，选中 `main` 后运行。测试和构建通过后，从该次运行的 **Artifacts** 下载压缩包。解压后运行其中的 EXE。手动构建的预览文件保留 7 天，未做代码签名。

## 从源码运行

使用 Windows 10/11 x64、WebView2 Runtime、Rust 稳定版 MSVC 工具链和 Visual Studio 的「使用 C++ 的桌面开发」工作负载。环境准备可参考 [Tauri Windows 开发指南](https://v2.tauri.app/start/prerequisites/)。

在项目根目录的 PowerShell 中执行以下命令。

```powershell
Set-Location src-tauri
cargo run --locked
```

检查和构建独立可执行文件时，在 `src-tauri` 目录运行以下命令。

```powershell
cargo fmt --check
cargo test --locked
cargo build --release --locked --features custom-protocol
```

生成的应用位于 `target/release/webspeak-moxianbao-desktop.exe`。直接运行需要已安装 WebView2 Runtime，并能访问线上站点。仓库不包含服务端、账号或部署凭据。

## 开发计划

| 功能 | 进度 | 验收要点 |
| --- | --- | --- |
| 主窗口、托盘、单实例 | 已有代码 | 在实机验证麦克风授权、最小化、隐藏、恢复和退出 |
| 游戏语音覆盖层 | 计划中 | 可选择同频道或仅发言者，断线清空，支持鼠标穿透 |
| 桌面歌词 | 计划中 | 时间轴与译文同步，锁定后穿透，网页和桌面只显示一份 |
| 音效板全局快捷键 | 计划中 | 支持播放和停止、按键冲突提示、预加载，以及频道与本地播放区分 |

实施前请阅读[站点对接与验收清单](docs/integration.md)。

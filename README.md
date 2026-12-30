# Webspeak-魔仙堡-Desktop

魔仙堡语音的 Windows 桌面客户端。Tauri 2 和 WebView2 承载[魔仙堡站点](https://ts.xiaolan0v0.online/)，共用原有通话、点歌台、一起看和音效板。

## 快速上手

启动 EXE 后输入昵称，按需授权麦克风并进入语音空间。未进频道也可以打开右上角的「桌面设置」，点「预览 10 秒」查看模拟发言状态与双行歌词。预览不录音、不播放音效。

| 功能 | 如何使用 |
| --- | --- |
| 语音覆盖层 | 顶栏开关显示同频道成员。桌面设置中可改为仅发言者，隐藏本人或点歌机器人，拖动横向和纵向滑块调整位置。 |
| 桌面歌词 | 进入频道后点「桌面歌词」或点歌台的「词」。拖动歌词可调整位置，悬停显示双行、译文、切回网页、锁定及关闭操作。锁定后从顶栏解锁。 |
| 全局快捷键 | 打开「音效快捷键」，勾选启用。添加绑定，选择服务器或本地音效，点击按键框并按下组合键，最后保存。建议同时给「停止全部音效」分配一个键。 |
| 常驻托盘 | 右键托盘图标手动隐藏，通话和麦克风可继续工作。单击托盘图标或再次启动可唤回。关闭主窗口或选择「退出魔仙堡」结束程序。 |

**音效默认沿用网页当前模式。** 在音效板切到「仅本地」可先自行试听。「播入频道」时即使闭麦也可能向频道发送音效。快捷键默认关闭，未连接时不触发播放。支持 Ctrl 或 Alt 加字母、数字、小键盘，可加 Shift，也可用功能键（F12 除外）。音效库中的素材需先收藏到本地或加入服务器列表。

建议使用窗口化或无边框全屏游戏。独占全屏下的浮窗显示取决于系统和游戏。

## 数据与更新

应用优先使用当前用户的 LocalAppData，无法写入时尝试 EXE 同级的 `WebspeakData`。无需管理员权限，建议放在自己的可写目录。更新前退出旧版，保留数据目录，只替换 EXE。不要将个人数据目录一起分享。浏览器、早期临时预览和正式客户端的数据各自独立。

若启动后迟迟没有窗口，可在可写目录使用 [带日志的启动脚本](tools/launch-with-log.cmd)。将脚本放在 EXE 旁，文件名从 `应用名.exe` 对应改成 `应用名.诊断.cmd`，双击脚本后在同目录查看 `startup-数字.log`。脚本通过 Windows PowerShell 启动同一个 EXE，保留系统权限提示，运行期间不需要修改执行策略。

## 构建

在 [Actions → Windows EXE](https://github.com/xiaolan0v0/Webspeak-Moxianbao-Desktop/actions/workflows/windows.yml) 选择 **Run workflow**。成功后可从该次运行的 **Artifacts** 下载压缩包，构建产物保留 7 天，未做代码签名。

本地开发需要 Windows 10/11 x64、WebView2 Runtime、Rust 稳定版 MSVC 工具链、Visual Studio 的「使用 C++ 的桌面开发」工作负载。模型测试使用 Node.js 22 或更高版本。

```powershell
node --test tests/model.test.mjs
Set-Location src-tauri
cargo fmt --check
cargo test --release --locked --features custom-protocol
cargo build --release --locked --features custom-protocol
.\target\release\webspeak-moxianbao-desktop.exe
```

[站点对接说明与实机测试](docs/integration.md)包括独立的 Windows 联调命令。仓库不包含线上账号或部署凭据。

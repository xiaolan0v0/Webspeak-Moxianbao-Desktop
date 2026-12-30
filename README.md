# Webspeak-魔仙堡-Desktop

魔仙堡语音的 Windows 桌面客户端。Tauri 2 和 WebView2 承载[魔仙堡站点](https://ts.xiaolan0v0.online/)，共用原有通话、点歌台、一起看和音效板。

## 快速上手

启动 EXE 后输入昵称，按需授权麦克风并进入语音空间。升级前请等待通话结束，从托盘退出旧版。多个版本共用单实例，启动另一个版本会唤回当前窗口。

| 功能 | 操作 |
| --- | --- |
| 语音覆盖层 | 顶栏选择「关闭」「同频道成员」或「仅发言者」。点旁边的设置按钮，分别隐藏自己、点歌机器人，在屏幕示意图中点击、拖动或用方向键定位。点「重置」回到主屏偏左居中。 |
| 桌面歌词 | 进入频道后用点歌台的「词」统一控制。直接拖动歌词。悬停后从右侧齿轮切换网页或桌面，调整字体、颜色、字号、透明度、双行、译文、背景模糊、阴影与描边。锁定后鼠标穿透，再点带锁的「词」解锁。 |
| 音效轮盘 | 点「音效轮盘」可静音预览。勾选「启用全局快捷键」，按需将 F8 录制成其他组合，保存后按一次呼出，按第二次收起。旧版单音效快捷键不会自动启用。 |
| 托盘 | 右键托盘图标可隐藏主窗口并保持通话。单击图标或再次启动可唤回。关闭主窗口或选择「退出魔仙堡」结束程序。 |

### 游戏中使用轮盘

每页 8 个音效，从正上方开始顺时针编号。滚轮或 Page Up / Page Down 循环翻页，左键点击或用主键盘 1–8 选中播放，点击中心或按 0 停止。右键、Esc 或再次按呼出键取消。切换前台应用或 15 秒后自动关闭。只有轮盘出现时才临时注册这些选择键，若某个数字被其他程序占用，对应位置不显示数字。

轮盘默认关闭，允许录制功能键（F12 除外）和 Ctrl 或 Alt 加字母或数字，可加 Shift。未加入频道时只做无声预览。音效沿用网页「仅本地」或「播入频道」设置，**播入频道时闭麦也可能发送音效**。收藏音效库的素材后才会出现在服务器或本地列表。

推荐无边框全屏。轮盘在鼠标所在屏幕居中置顶，保留前台游戏焦点，不向游戏注入代码。游戏可能同时响应滚轮，遇到冲突请用翻页键。真独占全屏、部分反作弊限制或系统快捷键占用会影响显示和输入。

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

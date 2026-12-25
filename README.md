# S198 按键映射 · 托盘面板

把 S198（Whiftec WKB-NUC-F198）键盘顶部那 5 个独立键（P1–P5，官方名 A1–A5）变成你自己定义的功能键。常驻托盘、开机自启、按下去就有反应。

![S198 顶部的 P1–P5 五个独立键](docs/images/keyboard-p1-p5.jpg)

- 主程序 `keymapper.exe`，约 **350 KB**，常驻内存约 **16 MB**，无控制台窗口。
- Rust + 原生 Win32，**零第三方依赖**，不装运行库。
- 随程序附带 `wkb/`（4 个文件，约 1.5 MB）：键盘服务 `wkbsvc.exe` 及其运行库、配置。首次运行弹 UAC 授权后自动注册 `wkb-service` 指向随附副本，**无需安装官方 Keyboard Engine 软件**。源码副本在 `keymapper/vendor/wkb/`，由安装包一并装到 `{app}\wkb\`。
- 标准安装包：运行根目录 `build.bat`（`cargo build --release` → 清空 `dist/` → Inno Setup 6 编译根目录 `keymapper.iss`），**`dist/` 每次构建后只含一个 `keymapper-Setup-<版本>.exe`**。安装到 Program Files，安装时直接注册 `wkb-service`，卸载时清理服务；带键盘图标 `icon.ico`。发布清单在 `release/latest.json`。
- 背光与指示灯保持正常（用官方服务的「过滤模式」，不进入会让灯闪的测试模式）。

## 一、这 5 个键是什么

| 物理键 | 官方键码 | 官方名称 | 不运行本程序时的行为 |
|---|---|---|---|
| P1 | 488 | A1 | 输出小键盘数字 1 |
| P2 | 489 | A2 | 无输出 |
| P3 | 490 | A3 | 无输出 |
| P4 | 491 | A4 | 无输出 |
| P5 | 492 | A5 | 无输出 |

P2–P5 在普通模式下不产生任何标准 Windows 键盘事件，只有官方后台服务知道它们被按了。本程序借这条通道把它们接出来。

## 二、怎么用

1. 双击 `keymapper.exe`。面板打开，左侧 5 块方格就是这个键盘上的 5 个键。
2. 点一块格子选中它，右侧改成这个键的设置。
3. 选动作：
   - **组合键** — 点「录键」，然后按住要用的组合键（例如 `Ctrl+Shift+M`）再松开；Esc 取消。
   - **启动程序** — 填程序或脚本路径，可加参数。支持 `.exe`/`.bat`/`.cmd`/`.ps1`/`.lnk`，也可以直接选一个文档。
   - **打开** — 填网址、文件或文件夹路径，用系统默认方式打开。
   - **无动作** — 这个键不做事。
4. 点「保存并生效」。格子会翻一次，把新内容翻上来。
5. 点右上角关闭按钮 ×（或按 Esc）→ 窗口收起，**程序继续在托盘工作**。

![面板：左侧 5 个键，右侧编辑当前键的动作](docs/images/keymapper-panel-redacted.png)

### 按键时的反馈

按一下实体键，你会看到：

- 右下角弹出小牌：`P1 / Ctrl + Win + Alt`，约 1.8 秒后消失；
- 托盘图标亮一下；
- 面板打开着时，对应格子闪一次琥珀色边框，底部记一条「最近触发」。

这三种都在不打断你正在做的事的前提下告诉你「按到了、做了」。

### 快捷键

| 键 | 作用 |
|---|---|
| Ctrl+1…5 | 跳到对应键 |
| ↑ / ↓ | 上一个 / 下一个键 |
| Ctrl+S | 保存当前键 |
| Ctrl+T | 试一下当前键的动作 |
| Esc | 取消录制 / 收起窗口 |

## 三、更新

标题栏和面板左侧显示当前版本。托盘右键 →「检查更新」，或启动时自动检查（可在同一菜单关闭）。

更新走静态清单：客户端读取
`https://github.com/tiny-andr/fls198-function-key-mapping/releases/latest/download/latest.json`，
这是普通 Release 资产下载，跟随最新正式版，不经过 GitHub REST API。

- 发现新版本会列出更新日志，**只有你点「立即更新」才开始下载**。
- 下载后先比大小、再比 sha256，两项都对上才交给系统安装；任一不符即删除文件并报错。
- 可以「稍后」或「跳过此版本」，状态跨重启保存。

## 四、配置文件

优先 exe 同目录的 `config.json`；目录不可写（例如装进 Program Files）时固定使用
`%APPDATA%\S198Keymapper\config.json`。不存在会自动生成默认配置。

```json
{
  "P1": { "action": "combo",  "keys": ["LCTRL", "LWIN", "LALT"] },
  "P2": { "action": "launch", "program": "C:\\Windows\\System32\\notepad.exe", "args": "" },
  "P3": { "action": "open",   "target": "https://www.bing.com" },
  "P4": { "action": "none" },
  "P5": { "action": "combo",  "keys": "LCTRL+LSHIFT+M" }
}
```

- `combo`：`keys` 可以是数组或 `+` 分隔字符串。键名支持 `LCTRL/RCTRL/LALT/RALT/LSHIFT/RSHIFT/LWIN/RWIN`、
  `A–Z`、`0–9`、`F1–F24`、`ENTER/ESC/TAB/SPACE/BKSP/DEL/INS/HOME/END/PGUP/PGDN/UP/DOWN/LEFT/RIGHT/PRTSC` 等，
  也接受 `0x5B` 这样的原始虚拟键码。
- `launch`：`program` + `args`。`.bat/.cmd` 用 `cmd.exe /C`，`.ps1` 用
  `powershell -NoProfile -ExecutionPolicy Bypass -File`，其余走 `ShellExecuteW`。
- `open`：路径、文档或 URL。
- `none`：不绑定。

手工改文件后需要重启程序（或重新点一次「保存并生效」）才会重新读取。

## 五、实现要点

1. 读 `C:\ProgramData\S198\wkb-app\service-state` 里的 `service_port`，连本地 TCP。
2. 私有协议：16 字节头 `0xB57E`(magic) + 方向 + 命令 + 长度 + 状态，后接 JSON。
3. 控制连接：`OPEN_DEVICE(7)` → `GET_DEV_INFO(16)` → `CONFIG_FILTER(3)` → `ENABLE_FILTER(1)`，
   之后每 30 秒重复一次 `GET_DEV_INFO` 作为心跳。官方服务会断开空闲约 120 秒的控制连接，
   而过滤配置绑在这条连接上；心跳失败即重建整条通道，否则放一阵子就会出现「按 P1–P5 无反应」。
4. 事件连接（第二条）：`OPEN_DEVICE(7)` → `EVENT_NOTIFY(4)`，之后服务端主动推送
   `{"function":7,"param":"P1"}` … `"P5"`。
5. 退出时 `DISABLE_FILTER(2)` + `CLOSE_DEVICE(8)`，键盘恢复出厂行为。

`CONFIG_FILTER` 的 108 字节负载把 488–492 五个键各绑定 `func=7` 和一个唯一 `param`，
这样服务端推事件时能分清是哪个键。

### 一个必须避开的坑

**不要在设备已打开的情况下再用第二条连接调用 `GET_DEV_INFO`。** 早期版本这么做过：
那条连接结束时发 `CLOSE_DEVICE`，会把整个设备关掉，键盘随即重连，之前下发的过滤配置全部失效，
表现就是「面板正常、但按 P 键毫无反应」。现在设备信息在控制连接上读取，只开一次设备。

## 六、日志与排错

日志写到 exe 同目录的 `keymapper.log`（目录不可写时写到 `%LOCALAPPDATA%\S198Keymapper\`）。
正常启动应看到：

```
[..] 启动，缩放 1
[..] 通道已建立，端口 49791
[..] 设备事件：::KMHID:DEVICE CONNECTED
[..] P1 按下（键码 488）
[..] P1 → 发送 LCTRL+LWIN+LALT
```

如果只有 `CONNECTED` 而按键无记录：

- 随附的 `wkb-service` 没在跑，或键盘没插在同一个 USB 口上（换口后服务要重新识别）；托盘右键 →「安装内置服务」可重新注册并启动（需管理员授权）；
- 官方 GUI 正开着并占用设备 —— 关掉它再试；
- 本程序被强杀过，键盘停在过滤状态 —— 重新运行一次本程序恢复。

## 七、已知限制

- 依赖随附的 `wkb/` 服务文件与 `wkb-service`；服务文件缺失或服务停止时，本程序只能提示「未找到官方驱动服务」。
- 不要和官方 Keyboard Engine GUI 同时操作同一设备。
- 强杀进程（任务管理器结束任务）不会走清理流程，键盘可能保持过滤状态；按上一节「日志与排错」的方法恢复。
- 过滤器只覆盖这 5 个键，其他按键不受影响。
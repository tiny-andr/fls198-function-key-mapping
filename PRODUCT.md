# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

> 记录说明：本产品是 Windows 原生桌面工具（Rust + Win32，无第三方依赖）。`Platform` 只接受 web/ios/android/adaptive，故记为 `adaptive`；真实目标平台见下方「Capabilities and Constraints」。以下事实来自本轮用户明确要求与已完成的实测，未经用户确认的推断已标注（推断）。

## Stack

delegated: Rust + 原生 Win32（自定义绘制 UI，GDI+ 图形 + 系统字体），零第三方 crate，单一 exe。

## Users

一个人，坐在自己的桌面前，用一把腹灵 S198 RGB 键盘（Whiftec WKB-NUC-F198）。键盘 F 键行上方有 5 个独立宏键（官方名为 A1–A5，用户称 P1–P5），其中只有 P1 默认有输出（小键盘 1），P2–P5 在普通模式下不产生任何 Windows 键盘事件。

他日常用语音输入法打字，主要诉求是把 P1 变成「Ctrl + 左Win + Alt」来唤起输入法语音输入；其余键留给启动程序、打开网页或脚本。他不想看到命令行黑框，也不想为了改一次映射去开官方驱动 GUI。

## Product Purpose

把这 5 个键变成用户自己定义的功能键：按下即执行一个动作（发送组合键 / 启动程序或脚本 / 打开文件或网址）。程序常驻托盘、可开机自启，配置在面板里完成，改完即生效。

成功的样子：用户在面板里给某个键选好动作、点保存、按一下那个键，动作立刻发生；关掉面板后程序仍在托盘里安静工作，背光和指示灯保持正常。

## Positioning

官方驱动只认识 A1–A5 这几个「宏键」，并且要用户去开它的 GUI、在它的模型里配置；本工具直接复用官方后台服务（wkb-service）的本地事件通道，用**过滤模式 + 事件订阅**拦截这 5 个键，而不是进入会让背光/指示灯闪烁的测试模式。因此它可以给这 5 个键绑定任意 Windows 动作（组合键注入、启动进程、打开 URL），并且不需要官方 GUI 参与。

## Operating Context

- 键盘：腹灵 S198 RGB（WKB-NUC-F198），官方驱动 `C:\Program Files\S198 Keyboard Engine (Standard)`，后台服务 `wkbsvc.exe` 常驻，端口写在 `C:\ProgramData\S198\wkb-app\service-state`。
- 键码：P1–P5 = 488–492（A1–A5）；在过滤配置里以 `param` 唯一标识回传，事件为 `{"function":7,"param":"P1"}`。
- 用户的工作方式：大部分时间在编辑器/聊天窗口里，用语音输入代替打字；改配置是低频操作（偶尔一次），平时只希望它安静地工作。
- 屏幕：2560×1440，100% 缩放，Windows 11（26H2）。

## Capabilities and Constraints

- 已实测：过滤模式（`CONFIG_FILTER` + `ENABLE_FILTER`）下灯效正常，5 个键的按下都会经 `EVENT_NOTIFY` 推送；普通字母键输入不受影响。
- 待用户实测：以过滤模式运行时，P1 是否稳定触发组合键（代码已完成，端到端未由用户确认）。
- 依赖官方 `wkbsvc` 服务；服务不在时本程序只能提示「未找到驱动服务」。
- 不要与官方 GUI 同时操作同一设备（会互相抢设备句柄）；本程序退出时会 `DISABLE_FILTER` + `CLOSE_DEVICE` 恢复。
- 用户明确要求：**不要出现命令行黑框**；托盘常驻；可开机自启；面板里能配置 5 个键的映射与额外功能（启动程序/脚本等）。
- 配置保存在 `%APPDATA%\S198Keymapper\config.json`（可读、可直接编辑；安装目录只放程序，不再使用 exe 同目录便携写入；旧版同目录配置首次启动时迁移）。
- 推断：动作的扩展方向还包括发送按键序列、带参数启动、工作目录等，本轮先做三种动作类型（组合键 / 启动程序 / 打开文件或网址）。

## Brand Commitments

无既有品牌资产。产品名沿用用户目录名与界面用语：「S198 按键映射」（推断，可改）。

## Evidence on Hand

- `_probe/keywatch3.log`：过滤模式下按 P1→P5 依次收到 5 条事件的服务端原始记录。
- `dist/config.json`：原型配置（P1 = Ctrl+Win+Alt）。
- 无真实截图/素材；界面中的按键图元由程序绘制。

## Product Principles

1. 按下去就发生：映射的延迟要低到听不出来，失败要能被看见（状态与最近一次触发）。
2. 安静地待在托盘里：常驻开销小，不抢焦点，不闪灯，不弹黑框。
3. 配置即所见：面板里改的东西就是马上生效的东西，不需要「重启程序」这种仪式。
4. 不替代官方驱动，只借它的通道；退出时把它恢复原样。

## Accessibility & Inclusion

- 键盘可达：面板所有控件可用 Tab 聚焦、Enter/Space 触发（推断为价值，非用户要求）。
- 对比度按正文 ≥4.5:1 执行；字号随系统 DPI 缩放。
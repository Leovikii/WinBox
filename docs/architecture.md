# 架构与开发入口

最终版本为 `3.1.0`，要求 sing-box 1.14+，验证边界见 [审查与验证报告](review.md)。沿用用户级 NSIS、默认普通权限、TUN/mixed 按需整进程提权、用户级自启和面向旧客户端的签名发布。WinBox 不安装服务。

## 最终版开发目标

WinBox 在最终版结束维护。每次应用启动都显示[单层双语提示](frontend.md#最终版启动提示)，由用户选择下载 Sing Man 并卸载 WinBox、仅卸载 WinBox 或取消。取消后保留 WinBox 原有功能。设置页 App version 行的 Sing Man 按钮再次打开提示。

WinBox 负责[下载安装包和清理自身](backend.md#最终版下载与卸载)。不探测 Sing Man 的安装状态或版本，不接管其更新、服务和配置。用户自行保存订阅和配置，在 Sing Man 中重新创建。无需修改 Sing Man 仓库。[专项验收](development.md#最终版专项验收)结果见[验证报告](review.md)。

## 模块

| 位置 | 职责 |
| --- | --- |
| `frontend/src/api/backend.ts` | 唯一前端 IPC、DTO、事件订阅边界 |
| `frontend/src/state/AppContext.tsx` | 初始化、业务状态/动作、低频应用、主题、流量、日志各自独立的上下文 |
| `frontend/src/components/`、`App.tsx` | Fluent 展示、业务弹窗和窗口交互 |
| `frontend/src/theme.ts`、`index.css`、`components/motion.ts` | 主题 token、产品布局、官方 presence 动效 |
| `frontend/src/utils/` | 纯数据处理；不依赖桌面运行时 |
| `src-tauri/src/lib.rs`、`main.rs` | 组装、插件、窗口/托盘、应用生命周期 |
| `commands.rs` | command 校验、配置/订阅/更新编排，UI/托盘共用业务入口 |
| `runtime.rs`、`core.rs` | 操作锁、状态、流量/日志、代理恢复及 sing-box 子进程 |
| `native_api.rs` | 原生 gRPC-Web 版本/网速、运行配置 API 与面板地址解析 |
| `storage.rs`、`models.rs`、`paths.rs` | JSON 持久化、默认值、唯一数据根与受控路径 |
| `updates.rs`、`startup.rs`、`handoff.rs` | 内核更新校验/暂存；启动参数；同账户一次性权限交接 |
| `retirement.rs`、`platform/cleanup.rs` | Sing Man 稳定版验签、历史任务与文件归属核查、NSIS 卸载交接 |
| `platform/windows.rs`、`platform/privileges.rs`、`platform/notifications.rs` | Windows 权限、进程身份/监听归属、用户级自启、代理、UWP、原生授权提醒 |

调用方向：React → backend.ts → Rust command/runtime → 存储、内核或平台。窗口材质与 Web 主题计算分离。按实际需求解耦，不预建跨平台工厂、消息总线、长期兼容桥或第二套状态来源。

## 数据与发行

- Windows x64，普通权限 manifest，WebView2；NSIS 当前用户安装到 `%LOCALAPPDATA%\Programs\WinBox`，数据根为 `appLocalDataDir()`，通常 `%LOCALAPPDATA%\com.leovikii.winbox`。
- `config/{settings,state,profiles}.json` 与 `config/overrides/{tun,mixed}.json`；`profiles/` 保存订阅；`core/` 保存 sing-box、生成配置和内核日志；根目录 app.log/轮转日志与 system-proxy.json 按需产生。
- 安装目录不写用户数据。旧 alpha.3 及更早版本仍只支持全新安装。仅在用户确认卸载后，最终版可按历史源码核实并清理旧版残留，不在正常启动或升级时迁移数据或删除旧任务。
- 旧客户端通过官方 Tauri updater 接收本版。最终版移除程序查更入口和运行时 updater，仅保留内核更新。具体边界见 [后端](backend.md)，构建及发布见 [开发指南](development.md)。

## 当前技术选择

准确版本以 `frontend/package-lock.json`、`src-tauri/Cargo.lock` 为准。以下为关键直接依赖的选型依据，升级时重新核查维护与许可。

| 依赖 | 用途与来源 |
| --- | --- |
| React/ReactDOM 19.3.0 | [React](https://github.com/facebook/react)，MIT；同版本，Context/hooks 足够，不引入另一状态框架 |
| Fluent components 9.74.7、charts 9.3.25 | [微软 Fluent UI](https://github.com/microsoft/fluentui)，MIT；稳定 v9 公开 API，AreaChart，避免 v8/preview 混用 |
| Fluent icons 2.0.341 | [微软图标](https://github.com/microsoft/fluentui-system-icons)，MIT；按原生尺寸选 Regular |
| OverlayScrollbars / React 0.5.6 | [官方项目](https://github.com/KingSora/OverlayScrollbars)，MIT；Fluent 无等价滚动区，保留成熟实现 |
| Tauri 2.11.5、updater 2.11.0（仅开发测试） | [Tauri](https://github.com/tauri-apps/tauri)、官方插件，MIT/Apache-2.0；opener/single-instance 复用官方实现 |
| windows 0.61.3 | [微软 windows-rs](https://github.com/microsoft/windows-rs)，MIT/Apache-2.0，微软持续维护；复用已锁定版本，启用 Security/Authorization、Registry、Threading、Shell、Environment、Globalization、TaskScheduler、COM/Ole/Variant 及 Data_Xml_Dom/UI_Notifications 绑定，不增加依赖；平台操作留在 Windows 边界，通知在 UI 线程创建，其余阻塞操作放工作线程 |
| ring 0.17.14 | [官方项目](https://github.com/briansmith/ring) · [发行源](https://crates.io/crates/ring/0.17.14)，Apache-2.0 AND ISC，第三方声明见上游 LICENSE。已有锁定依赖，直接复用其 Ed25519 验签。维护以安全修复为主，固定 Sing Man 发行公钥，换钥需重新发布。 |
| semver 1.0.28 | [dtolnay/semver](https://github.com/dtolnay/semver)，MIT/Apache-2.0，Tauri/updater 已使用且持续维护；复用锁定版本作为直接依赖，比较 Release 标签的 SemVer 优先级，忽略非法标签，不自行实现解析器 |
| Tokio、reqwest、serde、sha2、zip | 异步进程/网络/JSON/完整性及归档处理；不用 shell 插件管理动态下载的内核 |

原生 API protobuf 使用 [prost 0.14.4](https://github.com/tokio-rs/prost)（[版本信息](https://crates.io/crates/prost/0.14.4)），Apache-2.0，tokio-rs 项目持续维护；直接依赖精确锁定，prost-derive 同为0.14.4。只声明上游 StartedService 的所需字段，未知字段由 prost 跳过，不引入 protoc 构建依赖。网络与取消复用 reqwest/Tokio，移除不再使用的 tokio-tungstenite。上游 RPC 字段来源为 sing-box daemon/started_service.proto，协议限制见后端规范；未来上游字段变更须同步核对并回归。

GitHub 标志来自 [primer/octicons](https://github.com/primer/octicons)，MIT 原文在 `frontend/src/assets/github.LICENSE`。不打包微软系统字体。图标生成器在 `frontend/src/assets/icon-builder/`，托盘 SVG/ICO 和 README 截图仍有用途，不属于清理对象。

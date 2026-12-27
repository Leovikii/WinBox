# 验证、构建与发布

## 当前版本与验收

最终版 `3.1.0` 以 `3.0.0` 为开发基线，目标见[架构](architecture.md#最终版开发目标)。只推送 dev，由维护者手动 PR 到 main；合并后现有工作流负责正式发布。既有验证证据及边界见 [审查与验证报告](review.md)。发行继续使用当前用户 NSIS、普通权限安装及按需提权。保留旧版官方 updater 所需的发布资产。

## 最终版专项验收

以下为验收范围，已运行项目及限制见[验证报告](review.md)。在隔离的 Windows x64 环境使用测试配置，分别记录 UI、已安装程序及卸载后的结果。

- 普通启动、登录自启、最小化、通知冷启动每次可见且只提示一次。取消后功能可用，设置可重开，退出再启动仍提示。托盘恢复、重复激活和内部权限交接不重复弹出。
- 中文、英文及其他语言回退，浅深色、高对比度、缩放和窄窗口下检查真实渲染、切换中间帧、键盘焦点、链接目标与长按钮。未确认不能卸载，取消和预览无清理副作用，全程不叠加应用弹窗。
- 下载路径验证依赖代理联网、断网、签名或摘要错误、用户取消、文件被替换及安装器取消。仅卸载路径断网可用，不下载或打开安装包。预装并运行 Sing Man 时检查其服务、内核、配置和代理保持不变。
- 分别覆盖旧任务残留、同名无关任务、用户共享目录、代理快照损坏、UAC 拒绝、文件占用和重复操作。检查普通升级保留数据，最终版确认卸载后核对文件、注册表、快捷方式、进程与代理。重启登录超过 30 秒后复查旧任务及端口占用，不能将 10013 直接归因于 WinBox。

## 本地验证

Windows x64，Rust 1.97+ MSVC、VS C++ Build Tools、WebView2、Node 24.14.0（完整验证基线）、Tauri CLI 2.11.4。在仓库根：

```powershell
npm ci --prefix frontend
npm run build --prefix frontend
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --offline --all-targets -- -D warnings
node --test frontend/tests/logic.test.mjs
git diff --check
```

logic.test.mjs 直接加载 TypeScript，需支持类型擦除的 Node 22.18+ / 24+；CI 固定 Node 24.14.0。Rust 五个实机专项默认 ignored（两个核心测试、一个 UWP、一个不注册任务的 Windows 任务定义测试、一个联网获取并校验 Sing Man 正式版，仅在内存处理）：

```powershell
$env:WINBOX_TEST_CORE='C:/path/to/sing-box.exe'
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline real_core_start_stop_restart_without_system_proxy -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline real_native_api_panels_and_traffic -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline task_requires_matching_windows_account -- --ignored
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline real_sing_man_release -- --ignored --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline installed_uwp_apps_are_detected -- --ignored --nocapture
```

两个核心测试要求1.14+，在临时目录运行真实内核；第一个验证原生API的IPv4/IPv6就绪及启停，第二个验证Clash-only/原生-only/并存面板、认证和非零流量（仅临时loopback mixed代理，不写系统代理、不启动TUN、不访问外网）；UWP测试只读当前用户注册表，需要已安装UWP应用，受限沙箱可能无读取权限。自启使用当前用户注册表项，实际登录启动仍需人工验收。进程超时/退出/端口归属故障注入在常规测试中。

UI 回归使用工具目录安装的 Playwright 1.58.2（微软官方，Apache-2.0，持续维护；仅测试，不进入产品依赖），通过其 CLI 安装 ffmpeg 录屏组件，浏览器复用已安装 Edge。首次缺少 Cargo 缓存时先 `cargo fetch --manifest-path src-tauri/Cargo.toml --locked`，之后再用 offline 验证。

UI 回归：构建后另开终端 `npm --prefix frontend run preview -- --host 127.0.0.1 --port 4173`；使用已有 playwright-core 和已安装 Edge，在根目录运行：

```powershell
node frontend/tests/visual-checks.mjs C:/path/to/playwright-core
```

可设 WINBOX_TEST_URL、WINBOX_BROWSER_CHANNEL、WINBOX_EVIDENCE_DIR。脚本对生产bundle注入官方 MockIPC；涵盖离线模式保存逐帧稳定性、流量/日志局部渲染与日志合批、自启查询/操作失败及重新进入设置校准、生命周期延迟/失败/竞态、四卡逐帧不变量、菜单锚点/宽度、主题/焦点/弹窗/缩放。输出默认 frontend/test-results（忽略）；fixture不进入生产。MockIPC不能替代原生Mica、UAC、系统代理/TUN、托盘/自启、UWP保存和真实更新。

## 本机单 EXE 测试

```powershell
npm exec --prefix frontend -- tauri build --no-bundle --target x86_64-pc-windows-msvc -- --locked
```

产物为 `src-tauri/target/x86_64-pc-windows-msvc/release/WinBox.exe`，前端资源内嵌，不生成安装包；仍需系统 WebView2，默认普通权限，沿用用户数据目录。自启开启时记录这份 EXE 的实际路径，移动文件后应重新设置自启。这只是本机测试入口，不新增 portable 发行通道；正式发行继续使用 NSIS/updater。

## 构建与发布

```powershell
npm exec --prefix frontend -- tauri build --target x86_64-pc-windows-msvc --bundles nsis --no-sign -- --locked
```

产物：`src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/*-setup.exe`。主程序 PE Machine 应为0x8664；NSIS引导器的x86 stub不是应用架构。禁止ARM64/MSI/portable；本地未签名包只供测试，不入库、不作为Release输入。

`.github/workflows/build-and-release.yml` 将 Rust 测试/Clippy/NSIS 打包与 Edge 全量生产 UI 回归放在两个 Windows job 并行执行。保留前端构建与逻辑检查、Rust 常规/集成测试、rustfmt、all-targets Clippy、UI 失败证据、NSIS 产物及签名检查。原必需检查名称 Build Windows x64 NSIS 作为汇总门禁，仅两个 job 全部成功才通过；发布依赖此门禁，失败/取消/跳过均不能发布。UI失败仍上传 winbox-ui-failure（7天）。

Rust 使用 [Swatinem/rust-cache v2.9.2](https://github.com/Swatinem/rust-cache/tree/v2.9.2)，固定提交6323deb102c322ba6fcbdcafc7e3dddab59af2b6；LGPL-3.0，维护活跃（2026-08-06发布），仅CI工具。缓存Cargo下载与debug/release依赖编译产物，按工具链、Cargo清单/锁文件及编译环境自动隔离，清理工作区应用产物和增量缓存；额外缓存Tauri下载的NSIS工具。失败也保存可复用依赖，缓存不是发布资产。GitHub分支作用域隔离PR缓存，main不从PR取缓存；工具链变化、首次运行和缓存淘汰仍会冷编译。

[官方 @tauri-apps/cli 2.11.4](https://github.com/tauri-apps/tauri/tree/tauri-cli-v2.11.4) 作为锁定devDependency，MIT/Apache-2.0，Tauri官方持续维护；通过npm获取平台预编译CLI，替代cargo install。锁文件含上游多平台可选包，不改变产品只构建Windows x64的范围。CI使用 npm exec --prefix frontend -- tauri；同runner先构建前端，再通过临时配置清空beforeBuildCommand，避免打包重复构建，正常本地构建hook不变。UI runner独立构建同一提交，无跨job dist传递。

发行以该 workflow 为准：PR到main构建未签名x64 NSIS；合并main后使用Actions secrets签名并发布 `*-setup.exe`、同名 `.sig`、`latest.json`（windows-x86_64-nsis），不生成 updater ZIP。密钥不入库，版本含连字符发布为prerelease。检查 Rust/tauri/frontend版本一致，锁文件齐全；不得跳过签名或从本地包代替CI资产。

每次发布按改动范围验证：安装/升级/卸载和数据保留、真实三模式/启停/代理恢复、UWP保存、托盘/自启、WebView2缺失、错误签名/断网/回滚、浅深/缩放/键盘。迁移阶段关闭不等于未来版本可跳过这些常规发布检查。

## 最终版升级入口

旧版接收更新需使用已发布的旧 WinBox 客户端验证，单改最终版的版本号无法恢复已移除的查更逻辑。CI 继续产出签名和 latest.json。集成测试使用本地 HTTP 夹具验证旧客户端识别 3.1.0 并拒绝错误签名。正式签名安装需另验。

最终版设置的 App version 按钮仅打开引导。验证启动和点击均不请求旧版更新服务，内核升级、预发行通道、下载镜像、重试及更新日志继续可用。

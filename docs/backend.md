# 后端规范与契约

窗口启动：主窗口初始隐藏，`frontend_ready() -> {prompt, chinese}` 报告 React 已提交并返回首次提示与当前用户语言；Rust 的 StartupWindow 同时等待 setup 配置完成。最终版独立启动统一请求展示[启动提示](frontend.md#最终版启动提示)，包括最小化和登录自启，保留自动连接及授权规则。早到 Show 请求排队，就绪后 Show 正常恢复与聚焦。重复就绪不抢焦点。setup 后10秒未就绪时记录日志并放行待展示窗口，托盘仍可退出；迟到就绪不重复展示。此门控不代表内核已运行，不改变运行态契约。

## 最终版下载与卸载

`uninstall_winbox(download, progress)` 使用布尔值选择下载或仅卸载。Channel 值 0–99 为下载进度，100 表示进入清理阶段。`cancel_sing_man_download` 仅取消尚未提交的下载。启动、预览、取消均不触发下载或卸载。Rust 只接受两种明确的卸载意图，不接受前端传入的 URL、命令或清理路径。阻止重复提交及与内核替换并发执行。

1. **下载并卸载**。保持现有连接，查询 `Leovikii/sing-man` 最新正式版，下载 Windows x64 官方安装包到用户下载目录，避免覆盖已有文件。元数据优先从 raw.githubusercontent.com 读取，传输失败最多重试两次，再使用同仓库 GitHub Contents API。按 Sing Man 的 `release-metadata` 分支 `releases/v<version>/` 协议，以内置公钥验证原始清单的 Ed25519 签名，核对产品、版本、平台、架构、文件名、大小和 SHA-256。失败或取消仅清理本次暂存，保留 WinBox 及数据，不自动转入仅卸载。
2. **仅卸载**。完全跳过发行查询、下载和安装器启动，可离线执行。两条路径都不查询 Sing Man 是否已安装。
3. **共同清理**。停止 WinBox 所属内核，复用代理快照恢复仍由本实例管理的代理。恢复失败时保留恢复材料并暂停卸载。核实当前用户、任务动作、启动参数和目标路径后处理历史 `WinBoxAutostart` 任务、Run 项和相关启动记录，复查结果。需要提权时沿用同账户权限边界，取消或失败在原弹窗反馈。不得仅凭进程名、任务名或端口 7893 判断归属。
4. **卸载交接**。正常退出后由现有 NSIS 卸载器清理程序、协议、快捷方式、安装记录和已确认删除的用户数据（含缓存、日志、下载的内核）。自动卸载显式传递删除意图，不依赖静默模式下未显示的复选框，普通卸载和 `/UPDATE` 语义不变。旧版目录、更新备份及暂存文件按历史源码和实际归属逐项核实，不全盘扫描、不跟随重解析点越界、不递归删除用户自选的共享目录。不匹配的任务和文件保留。未发现历史任务时无法定位任意位置的便携版，用户指南提醒手动检查。已确认项目清理失败时提示重试。保留共享 WebView2、其他应用的代理与进程、系统端口排除范围及无法证明独占的 UWP 豁免。
5. **交接安装包**。仅下载路径在卸载完成后打开本次验证过的安装包，启动前复核文件完整性，用户自行安装。保留安装包供取消 UAC 或安装失败后重试。WinBox 已卸载时不承诺自动恢复。安装包交接和清理都不得依赖已退出的 WebView。

`3.1.0` 的当前实现与验证结果见 [审查与验证报告](review.md)。权限、发行和跨文件顺序提交边界保持不变。

权限约束：普通权限主进程，TUN/mixed 及 UWP 修改由统一权限边界检查；Windows 原生提权/降权与有限动作交接只在 Rust platform 内实现。跨账户交接拒绝，UAC 取消原实例保留，禁止任意路径/命令入口。用户级自启替代最高权限计划任务，旧任务仅在最终版确认卸载时核实清理。管理员状态下选择下载时先完成 Sing Man 验签，停止内核后交接普通权限卸载。

## 状态与进程

- 所有启停、重启、运行中档案/模式切换、内核替换共用 RuntimeState operation 锁。离线 save_mode 使用同一锁，不发布内核 busy；后台线程只原子更新 state.json，不重写设置、档案和覆盖配置，内核已运行时拒绝离线保存。用户选定模式与实际运行分开；停止/退出不清除持久模式。
- `CoreProcess` 只启动受控目录中的 `sing-box.exe run -c config.json`；先 `check` 验证生成配置。只管理自身子进程，停止核对镜像路径；优雅退出最多2秒，再 kill+wait，不按名称批量杀进程。
- sing-box 最低版本 1.14；启动和候选内核检查均拒绝旧版/未知版本并提示升级，不自动降级为 Clash 监控。版本仍由受控核心的 version 命令读取。
- spawn 不等于 ready：Windows GetExtendedTcpTable 核对本进程 TCP 监听归属，原生 `daemon.StartedService/GetVersion` 成功后再次核对 PID 与存活。gRPC-Web 使用 reqwest no_proxy/禁止重定向，单次500ms、重试间隔100ms、总限30秒；不依赖日志或固定成功延迟。就绪不是远端互联网可达证明。
- `native_api.rs` 实现 GetVersion 与 SubscribeStatus 的二进制 gRPC-Web；protobuf 由 prost 编解码。消息帧最多64KiB、未消费缓冲最多128KiB；校验 content-type、帧类型/长度、gRPC 状态和正常 trailers，不接受压缩帧或 text/base64 响应，不实现无用途的通用 gRPC 客户端。官方 1.14.3 这两个 RPC 已实测。
- 复用配置中第一个可解析、非 TLS 的原生 API listener（保留地址/secret）；没有时仅在生成配置补带随机 secret 的 loopback 原生服务，不改保存档案，不补 Clash API。只有 TLS listener 时使用独立本地监控接口，保留原服务的证书/认证策略，不绕过 TLS 验证。通配地址映射 loopback，IPv4/IPv6 均可；随机端口释放到核心绑定之间仍可能被其他进程抢占，启动失败按既有清理流程处理，不误报 ready。
- 网速订阅固定1秒（请求 interval 为10亿纳秒），使用 trafficAvailable、uplink/downlink，统一发布 B/s；不可用/负数归零。连接限5秒，连续5秒无完整有效样本则清零并重连；错误/结束后等待1秒再试，日志节流。取消/停止结束旧任务；前端 status=false 清空历史，流量成功不决定 running。
- Web UI 地址在启动时从生成配置解析并保存在该 CoreProcess，未应用的编辑不改变按钮目标。优先原生已启用 Dashboard（兼容布尔/字符串/对象配置），打开 HTTP(S) 根地址，让核心重定向；否则 Clash external_ui 打开 controller 的 `/ui/`，避免其带 secret 根路径的401。识别自定义端口、IPv6方括号、通配转loopback及原生TLS。未配置面板/地址不可用返回明确错误；点击时核对核心仍存活，secret 不进入浏览器 URL、日志或前端 DTO。
- stdout/stderr 持续消费，最终日志历史最多5000行；中间队列最多256行，每个输入行最多保留8KiB原始字节，超长行带截断提示。队列满时丢弃并聚合报告数量，不阻塞子进程输出；非法 UTF-8 以替换字符显示，转换后的字符串字节数可能大于8KiB，但仍有界。启动失败保留错误并停止子进程/尝试恢复代理。停止完成后发布真实状态，重启中途旧进程退出不能解除操作锁。

## IPC

设置枚举：自动连接显示 Smart / Always / Off，提交 `smart` / `always` / `off`。日志级别支持内核的 `trace`、`debug`、`info`、`warn`、`error`、`fatal`、`panic`；Default 提交空字符串，保留档案中的日志级别。显示文本与内部值按语义映射，不把标签直接作为 IPC 参数。

注册入口 `lib.rs`，Rust DTO/command 在 `commands.rs`，前端映射在 `api/backend.ts`；这三处及调用者/fixture 同步变更，不另维护全量重复签名表。参数/DTO 为 camelCase，持久字段保持已有 JSON 兼容。

| 事件/快照 | 含义 |
| --- | --- |
| `get_init_data` | running、coreBusy、startupStatus、设置、模式、档案、版本快照；自启状态另行查询 |
| `get_start_on_boot` / `set_start_on_boot` | Result<bool, AppError>；当前用户 Run 项实际配置状态，错误保留阶段及 HRESULT |
| `status: boolean` | 实际 ready/停止；前端不得用命令成功字符串覆盖更新的退出事件 |
| `state-sync: {tunMode,sysProxy}` | 确认模式，运行中切换成功后才提交选择 |
| `core-busy: boolean` | RAII 操作锁生命周期，包括失败/提前返回；stop→start 全程 true |
| `core-starting/stopping/restarting` | 过程文字，无 payload，不是进度或完成信号 |
| `startup-status: 'Detecting' / 'Standby' / 'Net Timeout' / null` | 自动连接检查阶段，同时保存在运行态并进入 startupStatus 快照；Detecting 禁用操作，其他阶段解除检测锁。替代只发瞬时 core-lock/log 的旧实现，前端 lifecycle revision 防止迟到快照覆盖新事件；内核操作开始清除旧检查结果 |
| `traffic-update: {upload,download}` | B/s，停止清空；流量连接成功不是独立运行态来源 |
| `log: string` / `onAppLog: string` | 状态/错误提示；追加的应用日志 |
| `download-progress: 0..100` | 仅用于内核更新 |

现有命令仍有 Success/Stopped/Already stopped、config-missing 与 Error 字符串；部分 Result 使用 AppError(code,message)，backend.ts 统一解包。重构返回类型时一起改调用者，不能只改一端。无调用者的旧 toggle_service 与前端托盘刷新命令已删除；托盘初始化/刷新由 Rust 生命周期负责。内核诊断读取/清理 commands 保留，前端无用途包装已删。

## Windows 与安全

通知点击采用 Windows 协议激活 `winbox-notification://open`，NSIS 按 Tauri 配置注册当前用户协议并在卸载时按路径归属删除。入口仅打开窗口：已有实例走 single-instance 回调并解除最小化；冷启动跳过自动连接，不接受任意命令、路径或连接参数。复用 WinRT 发送通知，不再依赖进程内 Activated 回调，因此不需要保留通知对象或新增运行时插件/服务。实际通知中心点击需用安装后的新通知验证，旧通知不会自动改写激活方式。

- `asInvoker` 默认普通权限；当前用户 Run 项 `WinBox` 保存当前 EXE 的绝对引用路径及 `-minimized -autostart`，原生注册表读取/写入并复核，不创建计划任务。不存在才表示关闭；读取失败必须报告。检测到 Windows Startup apps 禁用或未知审批状态时报告错误，引导用户在系统设置处理，不改写审批记录或绕过禁用。
- TUN/mixed 按实际生成配置的 TUN inbound 判断权限，前端、托盘、自动连接共用后端校验。权限等待单独事件/快照，不能作为 running/busy。开机 Smart 判断需要连接后仍须用户授权；每次自启最多发送一次 Windows 通知，点击仅打开主界面，不自动触发 UAC。托盘显示 `WinBox - Needs approval`。通知使用 windows 0.61.3 WinRT API 和 NSIS 已有开始菜单快捷方式 AUMID；系统勿扰/通知关闭可能隐藏通知，托盘与主界面状态仍保留。
- `handoff.rs` 支持连接、UWP 草稿恢复、删除已核实的旧任务及普通权限启动卸载器。回环地址随机端口和一次性令牌交接，双方核对进程、用户、会话及权限，接收方核对监听 PID。两个清理动作完成后直接退出，不创建新窗口。
- UWP 保存普通权限下先申请授权，交接仅带草稿、不自动修改豁免；新实例重新枚举后确认保存。不支持输入其他管理员账户来接管当前用户数据。
- mixed inbound 由 sing-box 写系统代理。记录原值及拥有值，持久化 system-proxy.json；正常停止仅恢复仍属于本应用的状态，不能清空其他软件新设置。所有启动（含权限交接）在 setup 中、开放命令及网络检测之前先恢复代理，不依赖自动连接开关、内核存在或管理员权限。恢复失败保留记录、暂停自动连接并显示主窗口；`get_init_data.proxyError` 保证前端加载后仍能显示错误。手动启动内核前重试恢复，成功才允许继续。以磁盘记录作为唯一恢复来源，读取/解析错误不能视为无记录；其他软件已修改代理时放弃旧记录，不覆盖它的新值。
- UWP 枚举 AppContainer Mappings；UTF-16 原生注册表读名称，HKEY_CURRENT_USER 的子路径不能再带 HKCU 前缀；资源名/空名回退包名或 SID，不丢行。SID 验证，CheckNetIsolation 参数数组调用，读取失败不能当作空豁免。
- capability 最小权限；command 自行校验。外链限制 HTTP(S)，远程 Markdown 不渲染高权限 HTML；日志不得泄露订阅 URL/凭据/配置内容。

## 存储、网络和更新

- 唯一 AppPaths 数据根；订阅路径由受控 ID 重建，不信任保存的绝对路径。保留默认值、未知兼容字段及旧 auto_connect 处理；坏 JSON/写入错误不能静默覆盖。单文件写入先创建唯一暂存文件、写入并 sync_all，再复用 Windows ReplaceFileW/MoveFileExW 替换。成功提交后的备份清理失败保留备份，不把已完成的写入报告为失败。失败保留目标/恢复材料，不承诺抵御所有断电或存储设备故障。
- Storage::update 在同一锁内读取最新快照、修改并只写变化的文件。网络下载在锁外，提交时检查档案仍存在且 URL 未变；订阅提交/删除与内核操作共用 operation 锁。模式写入只更新 state，档案切换回滚只还原 active_id，不能覆盖无关设置。
- 已知边界：多个 JSON 文件顺序提交，不是跨文件事务；真正需要崩溃一致性时再加 journal。不要把每文件原子替换宣称为全局事务。
- 运行配置仅做必要 serde_json 覆盖，保留无关字段；按 TUN/Proxy/Mixed 模式生成对应 inbounds，IPv6/日志语义不变，候选调用内核 check。默认 TUN 显式 auto_redirect=false；默认 mixed 为127.0.0.1:7893、set_system_proxy=true。新默认只作用于缺少覆盖文件及 Reset，不覆盖已保存自定义入站。保存入站要求对象且 type 匹配编辑页，其他合法字段不白名单限制；完整配置仍交核心 check。默认值以 models.rs/storage.rs 为准。
- 远程下载/元数据请求 UA `sing-box`；非2xx保留状态码。超时、大小、路径、架构校验不可省略。sing-box 精确官方 windows-amd64.zip，压缩64MiB、解压128MiB预算；核对 GitHub digest、拒绝越界归档，只提取目标 exe。普通 SHA-256 不等于发布者签名，镜像不得绕过校验。
- 内核：下载/校验/候选检查→停止→备份替换→按原状态启动/确认ready→清理；失败恢复旧内核/配置，恢复材料不能提前删。
- 退出：ExitRequested 立即 prevent_exit，单次通知下载取消并异步停止内核/恢复代理，完成后再次退出；UI 线程不等待操作锁。应用元数据/下载等待、内核下载可取消；开始内核替换/恢复后须完成清理，不强行中断提交。窗口关闭仍遵循 tray/quit/ask 设置。
- 日志为本地时间；app.log 10MiB轮转保留5份；启动清空当前 app/kernel 会话日志，记录 Application started/shutdown。

`check_update` 返回内核的 `{version, changelog}`。仅首次安装可省略 `update_kernel` 的 `expectedVersion`。最终版不注册程序查更及安装命令。

网络请求：包含测试版时每页100条扫描发布列表，按 SemVer 选最高版本（忽略草稿和非法版本；最多30页、总查询30秒，超限明确报错而不返回不完整候选），关闭时直接取正式版 latest；安装按已确认版本 tag 请求，不随 latest 漂移。元数据请求20秒，连接8秒，读取停滞30秒；订阅总时限120秒，内核包总时限30分钟，Sing Man 包总时限120秒。Sing Man/内核仅在整数进度变化时通知前端。保留系统代理、下载镜像、大小限制、验签/摘要与回滚；不缓存 Release 正文，保证重新检查可读取修改。

新增档案契约：`add_profile({id,name,url}) -> ProfileDto`，id 是前端草稿的稳定 UUID，Rust 再次校验 UUID/受控路径。相同 id/name/url 重试返回已保存档案，不重复添加；同 id 不同内容拒绝。TypeScript AddProfile 使用异常结果处理，全部调用者及 MockIPC 同步。其他字符串结果命令保持原契约，不进行无关全量改造。

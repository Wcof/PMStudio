# 运行观测与 Hook 诊断

## 已确认的故障

2026-12-05 的 `plan` WorkBuddy 会话实际执行 60 次 PM Studio MCP 调用（40 成功、20 领域错误），另有一次在宿主参数校验层被拦截。16:01:04 的 `task_finish` 成功，16:01:10 的显式 CLI Hook 返回通过。15:33:55 的原生启动 Hook 因旧任务产物登记文件缺失而中断；16:02:00 的结束 Hook 缺少起点。以上为宿主日志观测，不能由安装探测推出。

Hook 遍历全部完成任务时，将单个 `artifact_status` 的异常传播到整个起点保存流程。现在逐任务、逐产物保留错误；未变化的旧问题不阻断无关新任务，本轮新增、变化或新失效的问题仍要求处理。显式 `--task` 对被检查任务的错误保持失败。

WorkBuddy 本机发行包的 `parseHookOutput` 将 `continue:false` 解析为 `allowed:false`，但不设置 `blocking`；`executeStopHooks` 仅对带 `blocking` 的拒绝请求续跑。Buddy 适配改为 `hookSpecificOutput.permissionDecision:deny`，同时提供原因。三次相同失败后仍结束自动重试并保留未完成提示。测试应核对实际发行包解析结果；全会话续跑需要宿主实测，不能由本地输出代替。

## 入口和数据边界

```sh
"/absolute/product/.pm-studio/runtime/bin/pm-studio" --root /absolute/product diagnostics
```

`src/observability.rs` 是唯一日志写入者；CLI、MCP 调用边界及 Hook 的 `observe-hook --input -` 共用它。`diagnostics` 只读，不修改安装回执，也不把本次查询写成一次业务调用。安装／检查输出中的 `runtime_observation` 是诊断快照；之后须重新查询。

### 项目、任务与本次执行

内部 MCP 提供 `runtime_diagnostics`，参数为可选 `task_id`、`run_id`，与 CLI 共用诊断实现。查询本次执行必须同时提供任务 ID，不按“最后活跃任务”或相近时间猜测归属：

```sh
pm-studio --root /absolute/product diagnostics --task task-id --run run-id
```

执行协议集中在 [任务协议](../.agents/skills/pm-studio/references/workflow.md#run-observation)。新执行生成稳定的 `run_id`，本次重试沿用；新执行与会话接续可使用新 ID。工具顶层 `_trace: {task_id, run_id}` 将各调用关联到本次执行。CLI 可用当前子进程的 `PM_STUDIO_TASK_ID`、`PM_STUDIO_RUN_ID`；MCP 不读取共享环境中的活动任务来猜测每个请求。关联信封不参与业务操作指纹，同一操作重试仍复用原回执。非法 ID、未知字段、任务目标不一致或产物不属于所声明任务会在业务执行前被拒绝。

诊断格式为 schema 2，旧 schema 1 日志仍可读。`project_id` 是当前项目身份；`runs` 按任务、run 与 purpose 分组。`timeline` 展示最近 256 条匹配事件，包括开始／结束、阶段及任务修订的前后快照、方法及参考的版本与摘要、错误和门禁结果，超出时标记 `timeline_truncated`，完整保留窗口仍在原 JSONL 文件。阶段前后状态是旁路读取快照，不能代替业务事务回执或证明模型采纳了方法。

`task_state` 来自当前任务，明确标为 `current_task_across_runs`，不冒充某个 run 的独占结果。它复用 `StageResult.summary`、来源、证据和 `activities`，不新建执行计划。`activities` 仅保存工具标识、结果与引用；来源进入任务输入摘要，引用失效时仍按原有契约处理。`activity_origin:model_declared` 表示模型声明，不能计入 Studio 已观测的外部调用。旧记录缺少这些字段仍可读，表示未知。

独立搜索、浏览器等 MCP 没有经过 Studio 的传输边界，当前没有自动接入其宿主调用日志。核实其实际执行需结合宿主日志或外部工具回执；仅有阶段声明或来源文件不构成独立调用证明。探针不添加工具次数、固定顺序、设计风格或额外批准要求。

日志位于 `.pm-studio/runtime/observability/events.jsonl`，轮转保留 `.1`、`.2` 两份，每份最多 2 MiB。进程文件锁串行写入，等待上限 500 ms；创建权限为仅当前用户读写（Unix 0600）。路径拒绝符号链接。轮转仅处理本工具拥有的日志。诊断显式展示损坏行和未匹配的调用开始，不把不完整日志当全部成功。

每次工具调用记录开始与结束、运行版本、进程 ID、工具名、任务／产物 ID、耗时、结果与错误码。会话和请求 ID 保存摘要；无可靠宿主标识时为 `unknown`。不记录提示词、工具参数正文、响应正文、错误消息、凭据或完整本地路径，不上传网络。ID 是受长度／字符限制的关联标识，不能用于存放秘密。

`artifact_status` 保存实际 `gate_passed`、问题数、产物摘要与验收契约摘要。`artifact_check` 返回变更回执，因此另外读取并记录当前门禁快照；快照读取失败独立显示，不更改已成功提交的回执。`task_finish` 成功记录完成门禁结果。工具执行成功不意味着 `gate_passed:true`。

逐项 `checks` 同时显示 `reported_status` 和当前 `satisfied`：无报告为 null，失败／不可用保留原状态，曾通过但文件或证据过期时仍不满足。`check_execution:request_rejected` 表示请求被拒绝，不能算已经运行检查；`receipt_returned` 表示提交或幂等回放返回回执；关联的 `gate_snapshot` 使用 `parent_event_id` 指向该调用，`evaluated` 表示核心重新计算当前证据门禁。它不证明宿主在本次执行重新运行了浏览器或完成了真实视觉审阅。`latest_gates` 的产物键为 `purpose:artifact_id`，任务完成键为 `purpose:task:task_id`，两种目标不会同名覆盖。

Hook 记录 `UserPromptSubmit`、`Stop`、`ExplicitCheck`、无法解析的输入；包括起点是否保存、问题数、允许／请求阻断／重试耗尽。Hook 检查期间的领域 CLI 调用归为 `hook_check`，与原生事件分开。

Hook 保存实际检查的 `checked_task_ids`，内部任务／产物读取携带同一 `hook_invocation_hash`。原生 Hook 扫描多个任务时只关联被检查任务，不根据时间绑定某个 run；按 run 查询时，这类记录进入 `uncorrelated_task_events`，最多展示 64 条并标记截断。显式 `--task` 检查可通过子进程的 `PM_STUDIO_RUN_ID` 精确关联，但事件仍为 `ExplicitCheck`，不能冒充原生事件。AtomCode 当前没有原生 Hook 适配，执行显式检查并保留实际边界。

## 判读与限制

| `purpose` | 含义 |
| --- | --- |
| `setup_probe` | 安装器直接握手与测试调用，不能证明宿主实际使用 |
| `usage` | 未标记为安装／验证的运行调用；宿主身份只是声明值 |
| `hook_check` | Hook 内部读取任务及产物 |
| `verification` | 命令执行者显式标记的隔离或手动验收 |

可用 `PM_STUDIO_HOST`、`PM_STUDIO_SESSION_ID`、`PM_STUDIO_PURPOSE` 标记命令；MCP 使用客户端声明的已知名称，WorkBuddy 也可由其 `.workbuddy` 配置目录环境标识。未知名称不猜测。原生 Hook 的宿主参数和事件会话 ID 可关联，普通 MCP 不保证带对话 ID。日志是可修改的本地诊断资料，不是防篡改审计证书或授权证明。

`host_enforcement:not_verified` 表示日志无法单独证明宿主已续跑；`block_requested` 只证明 Hook 发出阻止请求。日志写入失败在 stderr 输出 `PM_STUDIO_OBSERVATION_FAILED`，不把成功业务提交改为失败。进程尚未启动、MCP 消息解析前、宿主提前拒绝的调用仍需宿主日志核对。保留窗口之外的历史不纳入统计。

`retention` 展示项目保留窗口的起止时间、轮转文件是否存在及所选范围内无起点的结束记录。`history_complete` 始终为 false，不承诺覆盖项目的完整历史。损坏行统计覆盖项目保留窗口；查询过滤、轮转或截断可能让配对信息不完整。没有观测到、关联未知与实际未执行是不同结论。

## 验收

1. 从当前源码重装后，以同一宿主参数执行安装 `--check`；探测只计入 `setup_probe`。
2. 在宿主新建项目会话，调用 `project_open` 和 `method_read`；诊断应出现 `usage:mcp`，并核对事件时间与版本。
3. 真实提交需求，检查启动事件、起点保存及同会话结束事件。显式检查应单列 `ExplicitCheck`。
4. 隔离任务未完成时，应观察 `block_requested` 及宿主续跑；转为等待时允许结束。不能为验收改写真实产品任务。
5. 旧任务缺文件、观测目录不可写、并发请求、非法字段与日志轮转由自动化验证；业务产物的正确性另按交付门禁验收。

## 本次验收记录

2026-12-12，2.3.4 的 72 项 Rust 测试、fmt、全目标 Clippy、Hook／安装器语法及 Skill 格式通过。新增回归验证真实 stdio MCP 的关联调用与只读查询、并发任务隔离、阶段声明不计入外部调用、逐项检查及过期／拒绝、显式 Hook 关联、旧日志兼容、截断／轮转和缺失任务诊断。安装探针实际读取诊断协议，仍不代替宿主加载。使用本机 Rust 1.96，最低 1.89、真实宿主续跑与独立外部 MCP 自动观测未验收；Demo／plan 未重装，RQG 因既有初始化错误无有效结论。证据在 `.tmp/run-probes/`，正式协议不依赖临时目录。

新版诊断只读复核旧 Demo：`room-booking-demo` 为 `waiting_input / synthesis`、revision 4，任务范围内 34 条事件，7 次 CLI 成功、9 次错误及 1 次失败 Hook；没有损坏或未配对事件。旧日志无 run ID，不补写归属，也不据此推断独立外部工具未调用。项目配置、任务与现存 JSONL 的前后摘要一致，已安装程序仍为 2.3.2。

2026-12-05，源码和 `plan` 已更新到 2.3.2。67 项 Rust、13 项真实 Chrome、35 项 Python 回归通过；格式、Clippy、Cargo 分发包编译与 Skill 格式检查通过。实际 WorkBuddy 发行代码解析旧输出得到 `blocking:false`，解析新输出得到 `blocking:true`；这证明协议适配结果，不代表模型已在真实会话中续跑。

`plan` 的安装及相同参数 `--hosts all --check` 通过，MCP 26 工具可用。重装前后的 99 份业务资料、任务和配置摘要一致，11 份 Skill 文件与源码一致。使用独立会话标识手动回放启动／结束 Hook，事件归为 `verification`，旧任务缺文件不再使起点保存失败。对当前开放平台任务的显式检查仍退出 2：共享规则契约及验收证据不满足新版要求，未沿用旧的通过结论。诊断无损坏行或未配对调用。

本次证据位于 `.tmp/runtime-observation/`；安装后的新 WorkBuddy 会话尚未纳入验收。后续真实使用应新增 `usage:mcp` 和 `usage:hook`，再结合宿主日志确认阻断后的实际续跑。

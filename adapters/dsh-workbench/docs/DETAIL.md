# PM Studio 工作台

这个插件把 PM Studio 3.0 工作台接入 DeepSeek Harness：

- 在左侧导航增加 **PM Studio** 面板，展示工作台首页、人的待办、Agent 任务、消息通知、统计指标与项目概览。
- 注册 `pm_studio_workbench_home`、`pm_studio_workbench_plugins`、`pm_studio_workbench_protocol`、`pm_studio_todo_create`、`pm_studio_todo_update`、`pm_studio_plugin_call` 工具，Agent 可以直接读取工作台或操作人的待办。
- 工作台核心仍由本地 `pm-studio` 程序提供；插件只做协议翻译和界面承载，不复制业务数据。

## 配置

插件行的 `config`：

```yaml
config:
  binary: /absolute/path/to/pm-studio
  projects: []
```

- `binary`：`pm-studio` 可执行文件路径；省略时使用环境变量 `PM_STUDIO_BIN` 或 `PATH` 中的 `pm-studio`。
- `projects`：可选项目根目录列表；省略时由核心读取最近项目和当前项目。

## 边界

- 人的待办由 `workbench_todo_*` 或待办插件管理；Agent 任务由 PM Studio 项目任务管理，不能在待办中勾选完成。
- 需要启用或安装消息、待办、任务插件时，使用工作台插件协议；第三方插件与 DSH 插件不是同一层。
- 完整工作台界面仍可通过独立 `pm-studio studio` 入口打开；本插件提供嵌入 DSH 的轻量首页。

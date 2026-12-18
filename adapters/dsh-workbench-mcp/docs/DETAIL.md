# PM Studio 工作台 MCP

配置型 bundle，通过 `@deepseek-ai/dsh-mcp-client` 以 stdio 启动 `pm-studio serve`，把 PM Studio 的 MCP 工具（包括 3.0 工作台工具 `workbench_home`、`workbench_todo_create`、`workbench_todo_update`、`workbench_plugins`、`workbench_plugin_install` 等）提供给 DSH Agent。

默认 `command: pm-studio`；若程序不在 PATH，请在插件行配置中改为绝对路径，或设置 `PM_STUDIO_BIN`。工作台个人数据遵循 `PM_STUDIO_HOME`，默认 `~/.pm-studio`。

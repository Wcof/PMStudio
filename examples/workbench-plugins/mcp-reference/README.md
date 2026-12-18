# mcp-reference — 标准外部 MCP 连接器模板

- `plugin.json`: `protocol: 2`, `runtime.kind: "mcp"`, `mcp.transport: "stdio"`
- `server.mjs`: 零外部依赖 Node.js MCP Server（initialize / notifications/initialized / tools/list / tools/call）
- `skills/usage/SKILL.md`: 渐进披露的使用说明
- `ui/panel.html`: 沙箱 iframe（无 allow-same-origin）通过 `pm-studio-plugin-v2` 的 `callPluginTool` 调用自身 MCP 工具

安装：`pm-studio workbench-action workbench_plugin_install --input '{"source":"<绝对路径>/examples/workbench-plugins/mcp-reference"}'`

首页加载不会启动子进程；首次 `workbench_plugin_tools` / `workbench_plugin_call` 才懒启动 stdio MCP。

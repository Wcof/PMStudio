# MCP 接入说明

本模板演示标准 MCP stdio 连接器的完整接入：`runtime.kind: "mcp"`、`mcp.transport: "stdio"`。

- 先用 `workbench_plugin_tools` 懒启动并发现 `echo` / `add`；
- 用 `workbench_plugin_call` 调 `echo`：`{ "message": "你好" }`；
- 沙箱面板通过 `pm-studio-plugin-v2` 的 `callPluginTool` 动作调用同一个 MCP 工具；
- 服务器不读取环境变量，不访问网络，只使用 Node 内置 readline。

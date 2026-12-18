# 工作台插件示例

PM Studio 3.0 的第三方插件示例。插件安装到个人工作台目录后，与内置消息、待办、Agent 任务一起出现在首页。

- [declarative-todos](declarative-todos/)：声明式插件，只提供 JSON 数据文件，不执行代码。
- [process-notes](process-notes/)：进程插件，通过 stdio JSON-RPC 提供快照、待办动作和 AI 工具。

安装前先启动或使用已安装的 PM Studio 3.0：

```sh
pm-studio workbench-action workbench_plugin_install --input "{\"source\":\"$PWD/examples/workbench-plugins/declarative-todos\"}"
pm-studio workbench-data --input '{}'
```

更完整的协议字段以 `pm-studio workbench-action workbench_protocol --input '{}'` 为准。

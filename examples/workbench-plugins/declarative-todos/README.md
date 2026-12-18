# 声明式示例插件

只包含 `plugin.json` 和四个 JSON 数据文件，没有可执行代码。安装：

```sh
pm-studio workbench-action workbench_plugin_install --input "{\"source\":\"$PWD/examples/workbench-plugins/declarative-todos\"}"
```

安装后首页会出现示例待办、消息、指标和“阅读清单”卡片；可在插件区禁用或移除。

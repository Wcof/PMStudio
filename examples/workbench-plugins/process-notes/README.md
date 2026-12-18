# 进程插件示例

通过 stdio JSON-RPC 响应 `snapshot`、`action` 和 `tool`。安装：

```sh
pm-studio workbench-action workbench_plugin_install --input "{\"source\":\"$PWD/examples/workbench-plugins/process-notes\"}"
pm-studio workbench-action workbench_plugin_call --input '{"plugin":"example-process","tool":"echo","input":{"message":"你好"}}'
```

进程插件在当前用户权限下运行，不是安全沙箱；只安装可信来源，并注意 `store.json` 会写入插件目录。

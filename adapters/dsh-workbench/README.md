# PM Studio 工作台 · DeepSeek Harness 适配插件

把 PM Studio 3.0 工作台作为 DSH 插件接入。Host 面注册工作台工具和同源数据路由；Client 面在 DSH 左侧导航增加 **PM Studio** 入口，并在主面板展示工作台首页。

## 安装

1. 先构建或安装 `pm-studio`，确认 `pm-studio --version` 为 `3.0.0` 或更新版本。
2. 在 DSH 的插件页选择 **Add plugin**，安装本目录；或使用 `plugin_manager` 的 `install_bundle` 指向本目录。
3. 若 `pm-studio` 不在 PATH，修改插件行配置：

   ```yaml
   config:
     binary: /absolute/path/to/pm-studio
   ```

4. 新会话或刷新后，左侧导航出现 **PM Studio**，主面板显示工作台首页；Agent 可调用 `pm_studio_workbench_*` 工具。

## 两种接入方式

- **完整界面 + 工具**：本目录，提供主面板与 Agent 工具。
- **轻量 MCP 工具**：`adapters/dsh-workbench-mcp/`，只注册 `pm-studio serve` 的 MCP 工具，不增加界面。

## 验证边界

本地构建只验证了清单、语法和 HTTP/CLI 协议；在 DSH 桌面中安装后的槽位渲染与工具调用需要按 DSH 当前版本实际验收。插件不修改 DSH profile，安装由用户在插件页确认。

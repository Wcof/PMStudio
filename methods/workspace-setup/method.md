# workspace-setup

重构配置，统一根目录。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 核对项目根、产物目录和已存在配置，已有项目用 project_open 读取有效修订。
2. Demo 使用独立工作区。持续项目保留源文件与历史产物，先用 import_discover 读取 V1 配置和文件盘点。配置冲突按用户当前意图选择 rules_file 或 artifact_root。按导入批次调用 import_prepare 查看映射和原文，再提交。
3. 个人库以用户指定绝对路径登记。第一次使用保留空知识库状态，已有 Markdown 直接参与检索。
4. 回读 project_id、mode、data_root 和 revision，记录用户请求的交付范围。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `setup-walkthrough.md`。业务结构、字段或示例参考 setup-walkthrough

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/setup/pm-setup/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

# option-generation

结合成熟模式与项目差异。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 先列成熟模式与本项目约束，生成覆盖同一用户目标的候选方案。
2. 每个方案说明适用用户、核心流程、依赖、成本及失败条件。
3. 用相同维度比较，指出可逆决策与需要长期承担的取舍。
4. 推荐方案附依据与待证假设，后续反馈通过新来源进入下一轮。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `ideation-example.md`。业务结构、字段或示例参考 ideation-example

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/discovery/pm-ideation/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

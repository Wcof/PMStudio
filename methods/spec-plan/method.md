# spec-plan

按用户要求选择 PRD 视图。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 从 TaskContract 选择当前需要的规格视图和深度。
2. 组织目标、范围、角色、场景、规则、数据、状态、异常与验收。
3. 所有条款引用知识记录 ID，假设与采纳决定保留状态。
4. 增量先运行 impact，修改受影响条款，再登记产物输入摘要。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `dual-form-example.md`。业务结构、字段或示例参考 dual-form-example
- `v1-pinned.md`。V1 历史约束的迁移依据

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/delivery/pm-prd/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

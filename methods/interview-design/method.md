# interview-design

保留访谈设计，输出关联来源。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 将研究问题拆为待验证的具体行为与决策背景。
2. 招募条件对应目标用户，问题围绕最近一次真实经历、替代做法和付出成本。
3. 提纲包含开场、事件回溯、追问和结束，避免把方案偏好当行为证据。
4. 访谈记录区分原话、观察和分析，研究结论引用可定位片段。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `interview-example.md`。业务结构、字段或示例参考 interview-example
- `interview-templates.md`。业务结构、字段或示例参考 interview-templates

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/discovery/pm-interview/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

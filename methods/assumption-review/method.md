# assumption-review

保留质询能力，按任务选用。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 从已提出的具体方案开始，找出决定结果的关键假设与反例。
2. 按业务依赖提问，上游方向先于下游实现。每次给出推荐、依据、主要代价与需要用户决定的点。
3. 已有材料可确定的信息直接复用。问题只用于尚无法合理确定、会改变范围或取舍的事项。
4. 把用户结论保存为 user_statement 来源，再由决定记录引用并说明采纳理由。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/discovery/pm-grill/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

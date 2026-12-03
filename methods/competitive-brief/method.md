# competitive-brief

关联竞品资料时效与适用对象。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 限定竞品、购买场景、受众与资料时间。
2. 记录可证明的能力差异、适用条件及相关原始来源。
3. 围绕客户异议编写比较与应对，保持事实边界。
4. 设置更新触发条件，过期资料需要再次核验。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `battlecard-example.md`。业务结构、字段或示例参考 battlecard-example

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/delivery/pm-battlecard/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

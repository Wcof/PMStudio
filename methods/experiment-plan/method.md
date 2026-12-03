# experiment-plan

假设、方案与判断条件关联。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 把假设转为可以证伪的预测和观测对象。
2. 定义实验组、对照、随机化单位、样本条件和指标。
3. 预先记录成功、失败、停止与回滚条件。
4. 关联隐私、业务风险和实验期间的护栏。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/delivery/pm-experiment/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

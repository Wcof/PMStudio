# conflict-recovery

重构依赖影响，使用实际错误。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 从结构化错误定位对象、预期修订和当前修订，保留失败调用的操作 ID 与原始输入。
2. 同一请求重试沿用 operation_id，内容改变时使用新 ID。RECOVERY_CONFLICT 需要核对事务原文与外部文件。
3. 知识变化后调用 impact，明确需要重做的阶段与产物。任务通过 task_revise 更新范围并重新获取依据。
4. 恢复后复验原失败用例与相关下游，保存真实结果。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `conflict-example.md`。业务结构、字段或示例参考 conflict-example
- `v1-pinned.md`。V1 历史约束的迁移依据

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/utility/pm-conflict-resolver/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

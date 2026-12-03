# task-orchestration

升级三维任务与自然语言路由。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 将用户目标填写为 TaskContract。interaction、scope、strategy 分别决定参与方式、交付维护范围和内外知识顺序。
2. 从内部知识找已有事实和决定。已有任务使用 task_resume，已完成任务的新需求使用 parent_id 建关联任务。
3. 研讨先展示业务结构和推荐，再聚焦影响方向的缺口。直接交付在授权内完成分析，记录合理假设。
4. 每次写入使用唯一 operation_id 和最近读取的项目 revision。阶段结果带 task_revision，发生冲突后重读相关记录。
5. 任务只有 task_finish 返回成功才算完成。等待条件、失败和未解事项保存到任务，接续时先核对失效输入。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `pipeline-example.md`。业务结构、字段或示例参考 pipeline-example
- `v1-pinned.md`。V1 历史约束的迁移依据

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/discovery/pm-need/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

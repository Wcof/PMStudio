# prototype-plan

保留设计来源、业务内容与检查。

## 适用与输入

根据用户目标由 method_search 发现。输入为当前 TaskContract、相关 ContextBundle、已有产物和宿主实际可用能力。知识来源需要保留稳定 ID。

## 业务步骤

1. 从任务范围提取本次页面及主要用户任务，读取实际已有设计或用户风格要求。
2. 制定 PrototypePlan，填写 design_basis、tokens、pages，每页包含 id、primary_job、trace_refs、required_text、actions、states。
3. 已有项目沿用其框架和组件。独立 Demo 选择能完成指定交互的实现，产物放入工作区 artifacts。
4. 页面根标记 data-trace-page，业务内容使用 data-trace-ref 对应输入记录。填充真实场景文案与样例数据，标明演示假设。
5. 运行页面主流程、异常反馈、键盘和焦点检查，核对移动布局、文本对比度及可见状态，保存报告和截图。
6. artifact_register 登记 plan 与依据。多文件交付列出 supporting_files，prototype_pages 将计划页面 ID 映射为浏览器导出 DOM 或实际 HTML。Scaffold 先构建运行再导出各路由，Pencil 使用可检查 HTML 导出，绑定其设计文件。artifact_check 接收实际 browser_interaction、accessibility、business_content、visual 证据文件。更改任一声明文件后重新登记和验证。

## 参考材料

需要具体公式、字段或示例时，使用 method_read 的 reference 参数读取下列材料。参考原文中的 V1 调度、固定交付集合和路径约定属于历史版本。当前任务采用 TaskContract、NextAction 和本方法的步骤。

- `v1-source.md`。V1 业务原文与历史流程。当前执行协议在 method.md 中。
- `design-style.md`。业务结构、字段或示例参考 design-style
- `prototype-templates.md`。业务结构、字段或示例参考 prototype-templates
- `sketch-prototype-example.md`。业务结构、字段或示例参考 sketch-prototype-example
- `technical-design.md`。业务结构、字段或示例参考 technical-design
- `v1-pinned.md`。V1 历史约束的迁移依据

## 结果与持续更新

分析结果通过 StageResult 保存。综合阶段填写 Assessment，结论关联 source_refs，阻塞问题列入 unresolved。长期决定保存采纳依据，默认取舍以假设记录。产物登记输入摘要，逐条验收引用真实证据，task_finish 检查通过后结束。下一轮从当前修订继续。

## 来源

升级自 `V1:skills/visualization/pm-sketch/SKILL.md@4e87e95`。本目录保留原始参考供业务核对，方法通过 MCP 按需读取。

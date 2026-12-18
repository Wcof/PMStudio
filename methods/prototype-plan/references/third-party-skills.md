# 第三方设计方法来源、许可与采用边界

本项目随包提供的是改编后的中文设计规则，入口为 `design-style.md`，平台规则为 `platform-web.md`、`platform-mobile.md`，评审为 `visual-review.md`。执行这些规则不需要访问外网或安装第三方 Skill。核验日期：2026-12-04。

## 已采用的方法

| 来源与固定修订 | 实际阅读文件 | 许可 | 本项目改编 |
| --- | --- | --- | --- |
| Anthropic skills `6e83444ffacecd38b93d1be8381967de84a427f6` | `skills/frontend-design/SKILL.md`、同目录 `LICENSE.txt` | Apache-2.0 | 从任务形成视觉方向、先核对设计计划再制作、真实内容与截图自评；移除统一风格禁令和固定选择数量 |
| Paul Bakaus / Impeccable `63469aab280ac4e0829ef97f85f7a224c85569ca` | `workspace/custom-skills/impeccable/reference/mode-operate.md`、`mode-read.md`、`adapt.md`、`critique.md`、`critique-rubric.md`、`foundations.md`；根 LICENSE、NOTICE.md | Apache-2.0，Copyright 2025 Paul Bakaus | 页面任务分流、任务与品牌适配、具体缺陷和复验；改写为 PM Studio 协议，不移植引擎、扩展、Hook、字体或素材 |
| Next Level Builder / UI UX Pro Max `b37ebc7a00bbc9052216b908d6e6c12e869bc9c2` | `.claude/skills/ui-ux-pro-max/SKILL.md`、根 LICENSE | MIT，Copyright 2024 Next Level Builder | 统一规范与页面例外、推荐结果适用性核对；不移植数据库、脚本、依赖或固定技术栈 |
| Vercel Web Interface Guidelines `434b7f91364665f2f733b310ec54809bf8f37937` | `command.md`、根 LICENSE；与 `vercel-labs/agent-skills@5a37a6329fbad3666c3207392a6a7c0110e92efb/skills/web-design-guidelines/references/command.md` 内容校验一致 | MIT，以随包许可原文为准 | 语义、焦点、表单、内容、导航与移动 Web 检查；删除不通用的文案、阈值和框架约定 |

这些改编由 PM Studio 于 2026-12-04 完成，不是第三方官方中文版本。完整许可通过同一方法的 `license-apache-2.0.txt`、`license-impeccable.txt`、`license-ui-ux-pro-max.txt`、`license-web-interface-guidelines.txt` 读取，并随安装包保留。Impeccable NOTICE 中的 ehmo 原生平台改编、字体和浏览器扩展依赖不在本次移植范围；本项目移动端规范直接核对平台官方文档、独立整理。

固定原文：

- https://github.com/anthropics/skills/blob/6e83444ffacecd38b93d1be8381967de84a427f6/skills/frontend-design/SKILL.md
- https://github.com/pbakaus/impeccable/tree/63469aab280ac4e0829ef97f85f7a224c85569ca/workspace/custom-skills/impeccable/reference
- https://github.com/nextlevelbuilder/ui-ux-pro-max-skill/blob/b37ebc7a00bbc9052216b908d6e6c12e869bc9c2/.claude/skills/ui-ux-pro-max/SKILL.md
- https://github.com/vercel-labs/web-interface-guidelines/blob/434b7f91364665f2f733b310ec54809bf8f37937/command.md

## 可选专用能力

产品研究到资产落地的操作入口见 `design-reuse.md`。2026-12-12 重新读取上述固定 UI UX Pro Max 正文和 MIT 许可，采用按产品／任务选择方向、主规范加页面例外、推荐需实测的方法，不复制数据库与脚本。已核对 shadcn 官方 Skill 与 Blocks 入口；候选设计文件的许可和兼容性仍需在实际采用时分别检查，不继承上游代码许可。

- Expo 官方 Skills：项目已有 Expo／React Native 时核对 SDK，再读取 `expo-native-ui`、`expo-design-system` 或 `expo-web-to-native`。研究固定版本 `expo/skills@1223b9b2e3e2081f6728369472601990515d9c58`，MIT；本次没有复制实现或安装依赖。
- ehmo/platform-design-skills：研究固定版本 `38dad6e1e3c7f0c430a87903b3237f52922e0f4c`，MIT。属于社区整理，不能标为平台官方 Skill；本次仅比较其平台分流，不移植全文或汇编 PDF。
- shadcn 官方 Skill：已有 shadcn 项目可使用其组件配置、查询和组合方法；本次只读取官方说明与正文，不复制或安装。入口 https://ui.shadcn.com/docs/skills 。

## 引入与更新规则

用户规则与已有项目契约优先。平台要求、品牌决定、设计建议分开；不得直接把所有 Skill 的偏好合并成硬禁令。更新时核对固定修订、正文及相对引用、许可与 NOTICE、脚本副作用、依赖和宿主要求；做同题前后效果验证后再替换内置版本。已有验证摘要在规范变化后按任务协议复核。

方法内容本身不授权安装软件、注册 Hook、修改全局配置或发布。确需执行第三方能力时使用已授权的项目范围，经 `capability_match/setup_plans` 保存具体来源、版本、配置和验证方式。离线时继续用内置规则，不尝试安装不可获取的候选包。

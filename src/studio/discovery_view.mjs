// WP5：三级置信度调研看板（挂载于 builtin:pm-discovery）。
// 复用项目既有 records 的 SourceKind / RecordStatus：已确认事实 / 外部实证观察 / 模型先验推断（待确认）。
import { api } from './client.mjs';
import { el, box, btn, small, chip } from './elements.mjs';

const sourceKindLabel = {
  user_statement: '用户原话',
  project_document: '项目文档',
  implementation_evidence: '实现证据',
  external_observation: '外部实证观察',
  model_inference: '模型先验推断',
};

function confidenceOf(record) {
  const kind = record.source?.kind;
  if (record.status === 'accepted' || ['user_statement', 'project_document', 'implementation_evidence'].includes(kind)) {
    return 'confirmed';
  }
  if (kind === 'external_observation') return 'external';
  if (kind === 'model_inference' && record.status === 'proposed') return 'inference';
  return 'other';
}

export function discoveryView(data, options = {}) {
  const element = box('discovery-view');
  let notice = '';
  let error = '';
  let busy = false;

  async function reload(message) {
    notice = message || notice;
    await options.onRefresh?.();
  }

  async function decide(record, decision) {
    if (busy) return;
    busy = true;
    try {
      const rationale =
        decision === 'accept'
          ? '用户在工作台确认采纳该模型推断为事实'
          : '用户在工作台标记驳回 / 替代该模型推断';
      await api('record_decide', { key: data.key, id: record.id, decision, rationale });
      notice = decision === 'accept' ? '已确认采纳为事实' : '已标记驳回 / 替代';
      await reload(notice);
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  async function dispatchResearch(record) {
    if (busy) return;
    busy = true;
    try {
      const question = record.revisit_when || record.rationale || record.title;
      await api('workbench_action', {
        tool: 'workbench_requests',
        input: {
          action: 'create',
          scope: 'project',
          project_root: data.root,
          kind: 'workbench',
          source_plugin: 'pm-discovery',
          prompt: `请核实调研记录 ${record.id}：${record.title}。待核实问题：${question}`,
          target: { file: null, anchor: null, digest: null, snippet: null, directory: null, board_id: null, selectors: [], record_id: record.id },
        },
      });
      notice = `已向 Agent 派单补研：${record.id}`;
      await reload(notice);
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  function recordCard(entry) {
    const record = entry.record;
    const group = confidenceOf(record);
    const card = el('article', 'discovery-card discovery-' + group);
    card.dataset.recordId = record.id;
    card.append(
      box(
        'discovery-card-head',
        el('strong', '', record.title || record.id),
        chip(record.status === 'accepted' ? '已确认事实' : record.status === 'superseded' ? '已替代' : record.status === 'proposed' ? '待确认' : record.status, group === 'confirmed' ? 'green' : group === 'external' ? 'blue' : group === 'inference' ? 'amber' : ''),
      ),
      el(
        'p',
        'discovery-body',
        (record.body || '').length > 240 ? record.body.slice(0, 240) + '…' : record.body,
      ),
      small(
        [
          sourceKindLabel[record.source?.kind] || record.source?.kind || '未注来源',
          record.source?.locator ? '来源：' + record.source.locator : null,
          record.source?.captured_at ? '采集：' + record.source.captured_at : null,
        ]
          .filter(Boolean)
          .join(' · '),
      ),
    );
    if (group === 'inference' || group === 'external' || group === 'confirmed') {
      const actions = box('discovery-actions');
      if (record.status === 'proposed') {
        actions.append(
          btn('确认采纳为事实', () => decide(record, 'accept'), 'button secondary'),
          btn('标记驳回 / 替代', () => decide(record, 'supersede'), 'link'),
        );
      }
      actions.append(btn('派单向外补研', () => dispatchResearch(record), 'link'));
      card.append(actions);
    }
    if (record.rationale) card.append(small('依据：' + record.rationale.slice(0, 200)));
    return card;
  }

  function draw() {
    element.replaceChildren();
    const groups = [
      {
        key: 'confirmed',
        title: '已确认事实',
        note: '用户原话 / 项目文档 / 实现证据，或已确认采纳的记录',
      },
      {
        key: 'external',
        title: '外部实证观察',
        note: '联网或外部资料观察，附来源链接与采集时间',
      },
      {
        key: 'inference',
        title: '模型先验推断（待确认）',
        note: 'AI 基于先验知识的推断，待你确认采纳或驳回',
      },
    ];
    const records = data.records || [];
    const buckets = new Map(groups.map((group) => [group.key, []]));
    const other = [];
    for (const entry of records) {
      const group = confidenceOf(entry.record);
      if (buckets.has(group)) buckets.get(group).push(entry);
      else other.push(entry);
    }
    const top = box(
      'discovery-toolbar',
      el('h2', '', '三级置信度调研看板'),
      small('来源类型与状态来自项目既有 records；左边是已确认事实，中间是外部实证，右边是待确认推断。'),
    );
    if (notice) top.append(box('notice', notice));
    if (error) top.append(box('notice recovery', error));
    element.append(top);
    const board = box('discovery-board');
    for (const group of groups) {
      const items = buckets.get(group.key) || [];
      const column = el('section', 'discovery-column discovery-' + group.key);
      column.append(
        box(
          'discovery-column-head',
          el('h3', '', group.title),
          el('span', 'count', String(items.length)),
          small(group.note),
        ),
        items.length
          ? box('discovery-list', items.map(recordCard))
          : box('empty', group.key === 'inference' ? '暂无待确认的模型推断' : '暂无记录'),
      );
      board.append(column);
    }
    element.append(board);
    if (other.length) element.append(box('discovery-other', el('h3', '', '其他 / 已替代记录'), box('discovery-list', other.map(recordCard))));
  }

  draw();
  return { element, dispose() {} };
}

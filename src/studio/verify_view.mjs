// WP6：验收复盘飞轮（挂载于 builtin:pm-verify）。
// 规则覆盖矩阵 = 项目 rule_contract 规则列表 + M4 ArtifactManifest 验收报告（只读） + 最新 design_measure 自检摘要。
import { api } from './client.mjs';
import { el, box, btn, small, chip, date } from './elements.mjs';

export function verifyView(data, options = {}) {
  const element = box('verify-view');
  let rules = [];
  let measure = null;
  let notice = '';
  let error = '';
  let busy = false;
  let loaded = false;

  const artifacts = data.artifacts || [];
  const designs = data.designs || [];

  function docForRule(id) {
    return (data.docs || []).find((doc) => (doc.body || '').includes('[' + id + ']'));
  }

  function prototypeTargetFor(artifactId) {
    const artifact = artifacts.find((item) => item.id === artifactId);
    if (!artifact) return null;
    const pages = Object.entries(artifact.pages || {});
    for (const [pageId, path] of pages) {
      const directory = String(path).split('/').slice(0, -1).join('/');
      const design = designs.find((item) => item.dir === directory);
      const board = design?.boards?.find((item) => item.id === pageId || item.file === String(path).split('/').pop()) || design?.boards?.[0];
      if (design) return { directory: design.dir, board: board?.id || board?.file || '' };
    }
    const design = designs[0];
    if (design) return { directory: design.dir, board: design.boards?.[0]?.id || '' };
    return null;
  }

  async function load() {
    loaded = false;
    try {
      const map = new Map();
      for (const artifact of artifacts) {
        for (const rule of artifact.rules || []) {
          if (!rule?.id) continue;
          map.set(rule.id, { ...(map.get(rule.id) || {}), ...rule, artifactId: artifact.id });
        }
      }
      for (const doc of data.docs || []) {
        try {
          const contract = await api('doc_read', { key: data.key, path: doc.path, mode: 'contract' });
          for (const rule of contract.rules || []) {
            map.set(rule.id, { ...(map.get(rule.id) || {}), ...rule, docPath: doc.path });
          }
        } catch {
          /* 非 Markdown 规则契约的文档忽略 */
        }
      }
      rules = [...map.values()].sort((a, b) => String(a.id).localeCompare(String(b.id)));
      measure = (data.events || []).find((event) => event.tool === 'design_measure') || null;
    } catch (e) {
      error = e.message;
    }
    loaded = true;
    draw();
  }

  async function repair(rule) {
    if (busy) return;
    busy = true;
    try {
      await api('workbench_action', {
        tool: 'workbench_requests',
        input: {
          action: 'create',
          scope: 'project',
          project_root: data.root,
          kind: 'workbench',
          source_plugin: 'pm-verify',
          prompt: `请修复验收缺口：规则 [${rule.id}] ${rule.decision || rule.title || ''} 尚未被原型覆盖或验收失败。`,
          target: { file: docForRule(rule.id)?.path || null, anchor: rule.id, digest: null, snippet: null, directory: null, board_id: null, selectors: [] },
        },
      });
      notice = `已发起修复派单：[${rule.id}]`;
      draw();
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  async function saveRetro(title, body) {
    if (busy) return;
    if (!title.trim() || !body.trim()) {
      error = '请填写复盘标题和复盘内容';
      draw();
      return;
    }
    busy = true;
    try {
      await api('retro_record', { key: data.key, title: title.trim(), body: body.trim() });
      notice = '已沉淀为可复用经验，可在知识库与 context_search 检索';
      draw();
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  function draw() {
    element.replaceChildren();
    element.append(
      box(
        'verify-toolbar',
        el('h2', '', '规则覆盖矩阵'),
        small('PRD 规则 × M4 ArtifactManifest 验收报告（只读） × 最新 design_measure 空间自检。'),
      ),
    );
    if (notice) element.append(box('notice verify-notice', notice));
    if (error) element.append(box('notice recovery', error));
    if (!loaded) {
      element.append(box('empty', '正在读取验收矩阵…'));
      return;
    }
    const matrix = el('table', 'verify-matrix');
    const thead = el('thead', '', el('tr', '', ['规则', '决定', 'PRD 定位', '原型定位', '验收报告', '覆盖状态'].map((text) => el('th', '', text))));
    const tbody = el('tbody');
    if (!rules.length) {
      tbody.append(el('tr', '', el('td', { colSpan: 6, className: 'empty' }, '尚无 rule_contract 规则，先到 PRD 一键生成规则契约。')));
    }
    for (const rule of rules) {
      const artifact = artifacts.find((item) => (item.rules || []).some((r) => r.id === rule.id));
      const covered = artifacts.some((item) => (item.rules || []).some((r) => r.id === rule.id));
      const failed = artifacts
        .flatMap((item) => item.reports || [])
        .filter((report) => report.status === 'failed')
        .length;
      const doc = docForRule(rule.id);
      const row = el('tr', 'verify-rule-row');
      row.dataset.rule = rule.id;
      const idButton = btn(`[${rule.id}]`, () => {
        if (doc) options.go('doc', doc.path, '', rule.id);
      }, 'link verify-rule-link');
      const docCell = doc
        ? btn('查看 PRD', () => options.go('doc', doc.path, '', rule.id), 'link')
        : small('未找到 PRD 章节');
      const fallback = designs.length
        ? { directory: designs[0].dir, board: designs[0].boards?.[0]?.id || '' }
        : null;
      const target = (artifact ? prototypeTargetFor(artifact.id) : null) || fallback;
      const protoCell = target
        ? btn('查看原型', () => options.go('designs', target.directory, target.board), 'link')
        : small('无原型关联');
      if (target) protoCell.dataset.boardId = target.board;
      const reportCell = artifact
        ? chip(artifact.progress?.state === 'passed' ? '通过' : artifact.progress?.state === 'pending' ? '待复核' : artifact.progress?.state || '未登记', artifact.progress?.state === 'passed' ? 'green' : artifact.progress?.state === 'pending' ? 'amber' : '')
        : small('未登记验收');
      const statusCell = covered && failed === 0 ? chip('已覆盖', 'green') : chip(failed ? '验收获缺' : '未覆盖', 'amber');
      const repairButton = btn('一键发起修复派单', () => repair(rule), 'link verify-repair');
      row.append(
        el('td', '', idButton),
        el('td', '', rule.decision || rule.title || ''),
        el('td', '', docCell),
        el('td', '', protoCell),
        el('td', '', reportCell, failed ? small(`${failed} 项失败`) : null),
        el('td', '', statusCell, covered ? null : repairButton),
      );
      tbody.append(row);
    }
    matrix.append(thead, tbody);
    element.append(el('div', 'verify-table-wrap', matrix));

    const measureText = measure
      ? `最新 design_measure 空间自检：${measure.outcome === 'success' ? '已执行' : '未通过'} · ${date(measure.time, true)} · ${measure.duration ?? 0} ms`
      : '最新 design_measure 空间自检：尚无记录（先对原型执行 design_measure）';
    element.append(
      box(
        'verify-summary',
        el('h3', '', '最新空间自检'),
        small(measureText),
        el('div', 'verify-legend', measure ? chip('自检已记录', measure.outcome === 'success' ? 'green' : 'red') : chip('未跑自检', 'amber')),
      ),
    );

    const title = el('input', { type: 'text', placeholder: '一句话结论，如“登录锁定规则需明确异常恢复”', 'aria-label': '复盘标题' });
    const body = el('textarea', { rows: 3, placeholder: '这次踩了什么坑、下次设计怎么做', 'aria-label': '复盘内容' });
    const form = el(
      'form',
      'verify-retro-form stack',
      el('h3', '', '沉淀为可复用经验'),
      small('提交后写入项目知识库（context_search 可检索），供下一轮向内调研直接命中。'),
      title,
      body,
      el('button', { className: 'button', type: 'submit' }, '沉淀为可复用经验'),
    );
    form.onsubmit = (event) => {
      event.preventDefault();
      saveRetro(title.value, body.value);
    };
    element.append(box('verify-retro', form));
  }

  draw();
  load();
  return { element, dispose() {} };
}

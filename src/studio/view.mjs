import { needsRecheck } from './status.mjs';
import { el, box, btn, small, chip, badge, date, markdown, icon, label } from './elements.mjs';

const short = (value, n = 42) => (value.length > n ? value.slice(0, n) + '…' : value);
export const titleFor = (t) => {
  const goal = t.contract.goal.trim();
  const lead = goal.split(/[：。；\n]/)[0];
  return short(lead.length >= 6 && lead.length < goal.length ? lead : goal);
};
const active = (t) => !['completed', 'cancelled'].includes(t.status);
const needsReview = (a) => ['pending', 'unreadable'].includes(a.progress.state);
const isDoc = (a, d) => a.path === d.path;
const matches = (a, d) =>
  [a.path, ...Object.values(a.pages || {})].some((p) => p?.slice(0, p.lastIndexOf('/')) === d.dir);
const primary = (d) => d.boards.find((b) => /^index\.html?$/i.test(b.file)) || d.boards[0];
const designName = (d) => (d.title === d.dir.split('/').at(-1) ? primary(d)?.title || d.title : d.title);
const marker = (kind, tone = kind) => el('span', 'marker ' + tone, icon(kind));
const quiet = (text) => box('empty', text);
const heading = (title, actions, count) =>
  box('heading', el('h2', '', title, count != null && el('span', 'count', count)), actions);
const fold = (title, ...body) => el('details', 'fold', el('summary', '', title), body);
const bullets = (items) =>
  el(
    'ul',
    '',
    items.map((x) => el('li', '', x)),
  );
const stack = (...items) => box('stack', items);
const inline = (...items) => box('row', items);
const textButton = (text, fn, symbol) => btn(text, fn, 'link', symbol);
function item(symbol, title, info, fn, tail, cls = '') {
  return btn(
    [
      marker(symbol),
      el('span', 'body', el('strong', { className: 'truncate', title }, title), info && small(info)),
      tail,
      icon('arrow'),
    ],
    fn,
    'item ' + cls,
  );
}
function filters(choices, selected, select) {
  return box(
    'row filters',
    choices.map(([key, name]) =>
      el('button', { type: 'button', 'aria-pressed': key === selected, onclick: () => select(key) }, name),
    ),
  );
}
export function artifactName(data, a) {
  const doc = data.docs.find((d) => isDoc(a, d));
  const design = a.kind === 'prototype' && data.designs.find((d) => matches(a, d));
  if (doc) return doc.title;
  if (design) return designName(design);
  if (a.path) return a.path.split('/').at(-1);
  if (/^req-[a-f\d-]{36}-prd$/.test(a.id)) return '需求文档';
  if (/^req-[a-f\d-]{36}-prototype$/.test(a.id)) return '交互原型';
  return a.id;
}
function preview(key, hash, alt, fallback) {
  const wrap = box('preview');
  const img = el('img', { alt, loading: 'lazy', onerror: () => wrap.replaceWith(fallback) });
  img.src = '/shot/' + key + '/' + hash;
  wrap.append(img, el('span', 'caption', '验收留图'));
  return wrap;
}
// results 是按键名序列化的映射，按工作流排列已保存的阶段，不补造缺失记录。
const stageOrder = ['context', 'knowledge', 'synthesis', 'delivery', 'validation', 'finish'];
const stagesOf = (task) =>
  Object.entries(task.results).sort(([a], [b]) => stageOrder.indexOf(a) - stageOrder.indexOf(b));
const statusNote = (task) =>
  ['waiting_input', 'waiting_capability', 'failed', 'cancelled'].includes(task.status)
    ? task.history.at(-1)?.summary
    : null;
function taskRow(t, go, summary) {
  const count = t.contract.artifacts.length;
  const info = [count ? count + ' 项交付目标' : '任务讨论', date(t.updated, true)];
  if (active(t)) info.unshift(label(t.stage));
  const b = btn(
    [
      marker(t.contract.parent_id ? 'iteration' : 'tasks', 'tasks'),
      el(
        'span',
        'body',
        el('strong', 'truncate', titleFor(t)),
        summary && el('span', 'task-summary', summary),
        small(info.join(' · ')),
      ),
      needsRecheck(t) ? chip('待复核', 'amber') : badge(t.status),
      icon('arrow'),
    ],
    () => go('task', t.id),
    'item task-card',
  );
  b.title = t.contract.goal;
  return b;
}
function docRow(d, go) {
  return item('docs', d.title, date(d.updated, true), () => go('doc', d.path), null, 'doc-card');
}
function artifactRow(data, a, go, includeOwner = true) {
  const p = a.progress;
  const checks = p.missing_or_failed_checks?.map(label).join('、');
  const owner = data.tasks.find((t) => t.contract.artifacts.includes(a.id));
  return item(
    a.kind === 'prototype' ? 'designs' : a.kind === 'document' ? 'docs' : 'review',
    artifactName(data, a),
    checks || a.path || (includeOwner && owner && titleFor(owner)),
    () => go('review', a.id),
    badge(p.state),
    'review-card',
  );
}
function tasks(data, go, filter = '') {
  if (!data.tasks.length) return quiet('还没有任务记录');
  const show = data.tasks.filter((t) => !filter || (filter === 'active') === active(t));
  const progress = new Map(data.artifacts.map((a) => [a.id, a.progress.state]));
  const events = new Map();
  for (const event of data.events) events.set(event.task, (events.get(event.task) || 0) + 1);
  function summary(t) {
    const items = [];
    const stages = Object.keys(t.results).length;
    if (stages) items.push(stages + ' 个阶段');
    const groups = new Map();
    for (const id of t.contract.artifacts) {
      const state = progress.get(id);
      groups.set(state, (groups.get(state) || 0) + 1);
    }
    for (const [state, count] of groups) items.push(count + ' 项' + label(state));
    if (events.has(t.id)) items.push(events.get(t.id) + ' 条执行记录');
    return items.join(' · ');
  }
  return stack(
    filters(
      [
        ['', '全部'],
        ['active', '未结束'],
        ['closed', '已结束或取消'],
      ],
      filter,
      (key) => go('tasks', key),
    ),
    show.length
      ? box(
          'panel task-list',
          show.map((t) => taskRow(t, go, summary(t))),
        )
      : quiet('没有符合条件的任务'),
  );
}
function records(data, go, kind) {
  const list = data.records.filter((x) => !kind || x.record.kind === kind);
  return stack(
    filters(
      [['', '全部'], ...[...new Set(data.records.map((x) => x.record.kind))].map((k) => [k, label(k)])],
      kind,
      (k) => go('knowledge', k),
    ),
    list.length
      ? box(
          'panel',
          list.map(({ record: r }) =>
            item(
              r.kind === 'decision' ? 'decisions' : 'knowledge',
              r.title,
              label(r.source?.kind || r.kind) + ' · ' + short(r.body, 80),
              () => go('record', r.id),
              badge(r.status),
              'record-card',
            ),
          ),
        )
      : quiet('还没有研究或决策记录'),
  );
}
function documents(data, go, filter, onFilter) {
  if (!data.docs.length) return quiet('还没有文档');
  const area = box('panel');
  function search(value) {
    onFilter(value);
    const docs = data.docs.filter((d) =>
      [d.title, d.path, d.body].some((v) => v.toLowerCase().includes(value.trim().toLowerCase())),
    );
    area.replaceChildren(...(docs.length ? docs.map((d) => docRow(d, go)) : [quiet('没有找到匹配的文档')]));
  }
  search(filter);
  return stack(
    el('input', {
      type: 'search',
      className: 'doc-filter',
      'aria-label': '搜索文档',
      placeholder: '搜索标题、正文或路径',
      value: filter,
      oninput: (e) => search(e.target.value),
    }),
    area,
  );
}
function ref(data, go, id) {
  const r = data.records.find((x) => x.record.id === id)?.record;
  const a = data.artifacts.find((a) => a.id === id.replace(/^artifact:/, '') || a.path === id);
  const d = data.docs.find((d) => d.path === id);
  if (r) return textButton(r.title, () => go('record', id), 'knowledge');
  if (d) return textButton(d.title, () => go('doc', id), 'docs');
  if (a) return textButton(artifactName(data, a), () => go('review', a.id), 'review');
  return small(id);
}
function linkedTasks(data, go, match) {
  const linked = data.tasks.filter(match);
  return linked.length
    ? box(
        'panel',
        heading('关联任务'),
        linked.map((t) => taskRow(t, go)),
      )
    : null;
}
function sourceActions(data, a, go) {
  const design = data.designs.find((d) => matches(a, d));
  if (a.kind === 'prototype' && design)
    return btn('打开画布', () => go('canvas', design.dir), 'button secondary', 'expand');
  if (data.docs.some((d) => isDoc(a, d)))
    return btn('查看文档', () => go('doc', a.path), 'button secondary', 'docs');
}
function taskTimeline(data, t, stages, go) {
  const current = active(t) && !Object.hasOwn(t.results, t.stage);
  return box(
    'panel',
    heading('AI 执行流程'),
    el(
      'ol',
      'task-timeline',
      stages.map(([stage, result]) => {
        const links = [...new Set([...result.source_refs, ...result.evidence])];
        return el(
          'li',
          '',
          el('strong', '', label(stage)),
          el('p', '', result.summary),
          result.activities.map((activity) =>
            box(
              'activity-report',
              inline(small('模型记录'), el('strong', '', activity.tool), badge(activity.outcome)),
              activity.evidence_refs.map((id) => ref(data, go, id)),
            ),
          ),
          links.length > 0 &&
            fold('来源与证据（' + links.length + '）', stack(links.map((id) => ref(data, go, id)))),
        );
      }),
      current &&
        el('li', { 'aria-current': 'step' }, inline(el('strong', '', label(t.stage)), badge(t.status))),
    ),
    !current && !stages.length && small('暂无阶段记录'),
    t.history.length > 0 && fold('更新历史', bullets(t.history.map((h) => h.summary))),
    fold(
      '任务信息',
      small(t.id),
      el('p', '', t.contract.strategy === 'search_first' ? '研究优先' : '需求拆解优先'),
      t.stale?.length > 0 && box('', '已变更的资料', bullets(t.stale)),
      t.issues.length > 0 && bullets(t.issues),
    ),
  );
}
function taskResearch(data, t, stages, go) {
  const refs = [...new Set([...t.inputs, ...stages.flatMap(([, r]) => r.source_refs)])];
  const assessment = t.results.synthesis?.assessment;
  if (!refs.length && !assessment) return null;
  const decisions = data.records.filter(
    ({ record }) => record.kind === 'decision' && refs.includes(record.id),
  );
  const sources = refs.filter((id) => !decisions.some(({ record }) => record.id === id));
  const research = assessment?.research;
  return box(
    'panel',
    heading('研究与决策'),
    assessment && box('', el('strong', '', '建议方案'), el('p', '', assessment.recommendation)),
    decisions.map(({ record: r }) =>
      item('decisions', r.title, label(r.kind), () => go('record', r.id), badge(r.status), 'record-card'),
    ),
    assessment &&
      fold(
        '研究过程',
        bullets(assessment.questions),
        el('p', '', assessment.domain_model),
        assessment.options.length > 0 && box('', '候选方案', bullets(assessment.options)),
        assessment.conflicts.length > 0 && box('', '分歧', bullets(assessment.conflicts)),
        assessment.search_limitations.length > 0 &&
          box('', '研究限制', bullets(assessment.search_limitations)),
        research && el('p', '', research.rationale),
        research?.comparisons.map((entry) =>
          box(
            'part',
            el('strong', '', entry.question),
            el('p', '', entry.observation),
            el('p', '', entry.applicability),
            el('p', '', entry.decision),
            ref(data, go, entry.source_ref),
          ),
        ),
      ),
    sources.length > 0 &&
      fold('参考资料（' + sources.length + '）', stack(sources.map((id) => ref(data, go, id)))),
  );
}
function taskReview(data, contract, stages, go) {
  const submitted = stages.flatMap(([, r]) => r.acceptance);
  return box(
    'panel',
    heading('交付与验收'),
    contract.artifacts.map((id) => {
      const a = data.artifacts.find((a) => a.id === id);
      return box('part', artifactRow(data, a, go, false), sourceActions(data, a, go));
    }),
    el('h3', '', '验收条件'),
    !submitted.length && small('暂无逐条验收证据'),
    el(
      'ol',
      'acceptance-list',
      contract.acceptance.map((criterion) => {
        const refs = new Set(
          submitted.filter((a) => a.criterion === criterion).flatMap((a) => a.evidence_refs),
        );
        return el(
          'li',
          '',
          criterion,
          refs.size > 0
            ? fold('已提交证据（' + refs.size + '）', stack([...refs].map((id) => ref(data, go, id))))
            : submitted.length > 0 && small('暂无验收证据'),
        );
      }),
    ),
  );
}
function taskDetail(data, t, go) {
  const c = t.contract;
  const stages = stagesOf(t);
  const unresolved = [...new Set(stages.flatMap(([, r]) => r.unresolved))];
  const parent = data.tasks.find((x) => x.id === c.parent_id);
  const note = statusNote(t);
  const log = data.events.filter((e) => e.task === t.id);
  return stack(
    box(
      'task-intro',
      inline(badge(t.status), needsRecheck(t) && chip('待复核', 'amber'), small(date(t.updated, true))),
      el('h2', 'goal', c.goal),
      parent &&
        inline(
          small('来源任务'),
          textButton(titleFor(parent), () => go('task', parent.id), 'iteration'),
        ),
      unresolved.length > 0 && box('notice', el('strong', '', '待确认'), bullets(unresolved)),
      !unresolved.length && note && box('notice', el('strong', '', '最近一次任务记录'), el('p', '', note)),
    ),
    box(
      'columns task-detail',
      stack(
        taskTimeline(data, t, stages, go),
        box(
          'panel task-log',
          heading('执行记录', log.length > 0 && textButton('查看全部', () => go('events', t.id)), log.length),
          log.length ? log.slice(0, 3).map((e) => eventRow(e)) : small('暂无与本任务关联的执行记录'),
        ),
        linkedTasks(data, go, (x) => x.contract.parent_id === t.id),
      ),
      stack(taskReview(data, c, stages, go), taskResearch(data, t, stages, go)),
    ),
  );
}

function documentPage(data, d, go, copy) {
  const registered = data.artifacts.filter((a) => isDoc(a, d));
  const article = markdown(d.body);
  const toc = box('doc-toc');
  const headings = [...article.querySelectorAll('h2, h3, h4, h5, h6')];
  if (headings.length) {
    toc.setAttribute('aria-label', '文档目录');
    toc.append(el('strong', 'doc-toc-title', '本页目录'));
    headings.forEach((heading, index) => {
      const id = 'doc-section-' + index;
      heading.id = id;
      const link = el(
        'a',
        { href: '#' + id, className: 'doc-toc-link level-' + heading.tagName.slice(1) },
        heading.textContent,
      );
      link.onclick = (event) => {
        event.preventDefault();
        heading.scrollIntoView({ behavior: 'smooth', block: 'start' });
        for (const current of toc.querySelectorAll('.doc-toc-link')) current.removeAttribute('aria-current');
        link.setAttribute('aria-current', 'true');
      };
      toc.append(link);
    });
  }
  return stack(
    inline(
      btn('复制路径', () => copy(data.root + '/' + d.path), 'button secondary', 'copy'),
      registered.map((a) =>
        textButton('查看验收 · ' + label(a.progress.state), () => go('review', a.id), 'review'),
      ),
    ),
    box(
      'doc-layout',
      box('panel reader', !/^# /m.test(d.body) && el('h2', '', d.title), article),
      headings.length ? toc : null,
    ),
    linkedTasks(data, go, (t) => registered.some((a) => t.contract.artifacts.includes(a.id))),
  );
}
function recordPage(data, entry, go, copy) {
  const r = entry.record;
  const related = new Set([
    ...r.source_refs,
    ...r.relations.map((x) => x.target),
    ...data.records
      .filter(
        (x) => x.record.source_refs.includes(r.id) || x.record.relations.some((rel) => rel.target === r.id),
      )
      .map((x) => x.record.id),
  ]);
  return box(
    'columns',
    box(
      'panel prose',
      inline(badge(r.kind), badge(r.status)),
      el('h2', '', r.title),
      markdown(r.body),
      r.rationale && el('h3', '', '依据'),
      r.rationale && el('p', '', r.rationale),
      r.revisit_when && el('p', '', r.revisit_when),
    ),
    stack(
      r.source &&
        box(
          'panel',
          heading(label(r.source.kind)),
          el('p', '', r.source.locator),
          small(r.source.captured_at),
          btn('复制来源', () => copy(r.source.locator), 'link', 'copy'),
        ),
      related.size > 0 &&
        box('panel', heading('相关资料'), stack([...related].map((id) => ref(data, go, id)))),
      linkedTasks(
        data,
        go,
        (t) => t.inputs.includes(r.id) || Object.values(t.results).some((s) => s.source_refs.includes(r.id)),
      ),
      textButton('复制文件路径', () => copy(data.root + '/' + entry.path), 'copy'),
    ),
  );
}
function review(data, go) {
  const current = data.artifacts.filter((a) => a.progress.state !== 'unregistered');
  const missing = data.artifacts.filter((a) => a.progress.state === 'unregistered');
  if (!data.artifacts.length) return quiet('还没有交付记录');
  return stack(
    current.length > 0 &&
      box(
        'panel',
        heading('已登记', null, current.length),
        current
          .sort((a, b) => Number(needsReview(b)) - Number(needsReview(a)))
          .map((a) => artifactRow(data, a, go)),
      ),
    missing.length > 0 &&
      box(
        'panel',
        fold(
          '未登记（' + missing.length + '）',
          missing.map((a) => artifactRow(data, a, go)),
        ),
      ),
  );
}
function reviewDetail(data, a, go) {
  const p = a.progress;
  const problems = p.missing_or_failed_checks || [];
  const shots = [...new Map((a.screenshots || []).map(([path, hash]) => [hash, path]))];
  return box(
    'columns',
    box(
      'panel prose',
      inline(badge(p.state), a.kind && chip(label(a.kind)), sourceActions(data, a, go)),
      el('h2', '', artifactName(data, a)),
      a.path && small(a.path),
      problems.length > 0 && box('notice', el('strong', '', '待检查'), bullets(problems.map(label))),
      p.verification_issues?.length > 0 &&
        bullets(p.verification_issues.map((s) => s.replace(/^[A-Z_]+: /, ''))),
      p.stale_inputs?.length > 0 && fold('已变更的资料', bullets(p.stale_inputs)),
      a.reports?.length > 0 &&
        fold(
          '历史验收记录',
          a.reports.map((r) =>
            box('part', inline(label(r.check), badge(r.status)), small(r.executor), bullets(r.evidence)),
          ),
        ),
      a.rules?.length > 0 &&
        fold(
          '业务规则',
          a.rules.map((r) =>
            box(
              'part',
              el('strong', '', r.decision),
              el('p', '', r.precondition, ' → ', r.effect),
              r.failure && el('p', '', '异常处理 · ', r.failure),
              r.source_refs.map((x) => ref(data, go, x)),
            ),
          ),
        ),
      a.plan?.journeys?.length > 0 &&
        fold(
          '用户流程',
          a.plan.journeys.map((j) =>
            box(
              'part',
              el('strong', '', j.actor, ' · ', j.outcome),
              bullets(j.steps.map((s) => [s.page, s.action, s.state].join(' · '))),
            ),
          ),
        ),
      shots.length > 0 &&
        fold(
          '验收留图（' + shots.length + '）',
          shots.map(([hash, path]) => preview(data.key, hash, path, small(path + ' 已变更或无法读取'))),
        ),
    ),
    linkedTasks(data, go, (t) => t.contract.artifacts.includes(a.id)),
  );
}
function eventRow(e, task, go) {
  return fold(
    inline(
      badge(e.outcome),
      el('strong', '', label(e.tool || e.event)),
      small(label(e.purpose) + ' · ' + label(e.host)),
      small(date(e.time, true)),
    ),
    task && textButton(titleFor(task), () => go('task', task.id), 'tasks'),
    small(
      [e.transport, e.run, e.error, e.duration != null ? e.duration + ' ms' : ''].filter(Boolean).join(' · '),
    ),
  );
}
function events(data, go, filter) {
  const task = data.tasks.find((t) => t.id === filter);
  const list = data.events.filter((e) => (task ? e.task === filter : !filter || e.purpose === filter));
  return stack(
    task
      ? inline(
          textButton(titleFor(task), () => go('task', task.id)),
          textButton('全部记录', () => go('events')),
        )
      : filters(
          [['', '全部'], ...[...new Set(data.events.map((e) => e.purpose))].map((k) => [k, label(k)])],
          filter,
          (key) => go('events', key),
        ),
    list.length
      ? box(
          'panel',
          list.map((e) =>
            eventRow(
              e,
              data.tasks.find((t) => t.id === e.task),
              go,
            ),
          ),
        )
      : quiet('没有匹配的执行记录'),
  );
}
export function render(data, { page, id, filter }, { go, copy, onFilter }) {
  const detail = (record, renderItem) =>
    record ? renderItem(data, record, go, copy) : quiet('此记录已不可用，请返回列表');
  switch (page) {
    case 'tasks':
      return tasks(data, go, id);
    case 'task':
      return detail(
        data.tasks.find((t) => t.id === id),
        taskDetail,
      );
    case 'docs':
      return documents(data, go, filter, onFilter);
    case 'doc':
      return detail(
        data.docs.find((d) => d.path === id),
        documentPage,
      );
    case 'knowledge':
      return records(data, go, id);
    case 'record':
      return detail(
        data.records.find((x) => x.record.id === id),
        recordPage,
      );
    case 'review':
      return id
        ? detail(
            data.artifacts.find((a) => a.id === id),
            reviewDetail,
          )
        : review(data, go);
    case 'events':
      return events(data, go, id);
    default:
      return tasks(data, go);
  }
}

// WP5：0-Token PRD 轻直操（挂载于 builtin:pm-documents）。
// 保留右侧悬浮目录；左侧规则徽章 / 锁 / 批注角标；双击原位编辑自动保存；
// 轻量 Markdown 表格改值；⌘I 派单；规则契约生成；AI 审阅浮条。
import { api } from './client.mjs';
import { el, box, btn, small, chip, markdown } from './elements.mjs';

const statusTone = { decided: 'green', assumed: 'amber', unresolved: 'red' };
const statusLabel = { decided: '已定', assumed: '假设', unresolved: '待定' };


function quickOutline(text) {
  const lines = String(text || '').split('\n');
  const found = [];
  let fence = false;
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index].trimStart();
    if (line.startsWith('```') || line.startsWith('~~~')) {
      fence = !fence;
      continue;
    }
    if (fence) continue;
    const match = line.match(/^(#{1,6})\s+(.+)$/);
    if (!match) continue;
    let raw = match[2].trim();
    const anchorMatch = raw.match(/\[([A-Za-z0-9_-]{1,100})\]/);
    const anchor = anchorMatch ? anchorMatch[1] : 'sec-quick-' + index;
    if (anchorMatch) raw = raw.replace(anchorMatch[0], '');
    const locked = raw.includes('<!-- pm:locked -->');
    raw = raw.replace('<!-- pm:locked -->', '').trim();
    found.push({
      anchor,
      level: match[1].length,
      title: raw,
      start: index,
      end: lines.length,
      locked,
      effective_locked: locked,
      is_rule: Boolean(anchorMatch),
      explicit: Boolean(anchorMatch),
      rule_status: null,
      comment_count: 0,
    });
  }
  for (let i = 0; i < found.length; i++) {
    for (let j = i + 1; j < found.length; j++) {
      if (found[j].level <= found[i].level) {
        found[i].end = found[j].start;
        break;
      }
    }
  }
  const sections = found.map((section) => ({
    ...section,
    content: lines.slice(section.start, section.end).join('\n'),
  }));
  return { file_digest: '', sections };
}

export function prdView(data, doc, options = {}) {
  const element = box('prd-view');
  let outline = doc.body ? quickOutline(doc.body) : null;
  let sections = new Map((outline?.sections || []).map((section) => [section.anchor, section]));
  let comments = [];
  let history = { entries: [], checkpoints: [] };
  let editing = null;
  let commentFor = null;
  let notice = '';
  let error = '';
  let busy = false;
  let activeAnchor = null;
  let selectedTocIndex = null;
  let disposed = false;
  let dialog = null;
  let requestAnchor = null;

  function bodyOf(section) {
    const lines = (section.content || '').split('\n');
    // 第一行是标题行；只取本章节自身正文，子章节由各自的卡片展示，避免重复渲染。
    let end = lines.length;
    for (let index = 1; index < lines.length; index++) {
      if (/^#{1,6}\s/.test(lines[index].trimStart())) {
        end = index;
        break;
      }
    }
    return lines.slice(1, end).join('\n').replace(/^\n+/, '').trimEnd();
  }

  async function load() {
    try {
      outline = await api('doc_read', { key: data.key, path: doc.path, mode: 'outline' });
      const anchors = (outline.sections || []).map((section) => section.anchor);
      const loaded = new Map();
      for (let index = 0; index < anchors.length; index += 16) {
        const got = await api('doc_read', {
          key: data.key,
          path: doc.path,
          mode: 'section',
          anchors: anchors.slice(index, index + 16),
        });
        for (const section of got.sections || []) {
          if (section.anchor) loaded.set(section.anchor, section);
        }
      }
      sections = loaded;
      const gotComments = await api('doc_read', { key: data.key, path: doc.path, mode: 'comments' });
      comments = gotComments.comments || [];
      history = await api('doc_read', { key: data.key, path: doc.path, mode: 'history' });
      error = '';
      draw();
    } catch (e) {
      error = e.message;
      draw();
    }
  }

  function showNotice(text) {
    notice = text;
    window.setTimeout(() => {
      if (notice === text) {
        notice = '';
        draw();
      }
    }, 3200);
  }

  async function afterSave(text = '已保存') {
    showNotice(text);
    await load();
  }

  async function saveEdit() {
    if (!editing || busy) return;
    const current = editing;
    busy = true;
    try {
      if ((current.value || '').trim() !== (current.original || '').trim()) {
        await api('doc_edit', {
          key: data.key,
          path: doc.path,
          action: 'replace_section',
          anchor: current.anchor,
          content: current.value,
          own_only: true,
          expected_digest: outline.file_digest,
          owner: 'human',
          actor_id: 'human',
          summary: '0-Token 原位编辑 ' + current.anchor,
        });
      }
      editing = null;
      await afterSave('已保存');
      await options.onRefresh?.();
    } catch (e) {
      error = e.message;
      editing = null;
      draw();
    } finally {
      busy = false;
    }
  }

  function beginEdit(section) {
    if (busy) return;
    const loaded = sections.get(section.anchor) || {};
    editing = { anchor: section.anchor, original: bodyOf(loaded), value: bodyOf(loaded) };
    draw();
    const area = element.querySelector('textarea.prd-editor');
    area?.focus();
    area?.setSelectionRange?.(area.value.length, area.value.length);
  }

  async function setLock(section) {
    if (busy) return;
    busy = true;
    try {
      await api('doc_edit', {
        key: data.key,
        path: doc.path,
        action: 'set_lock',
        anchor: section.anchor,
        locked: !section.locked,
        owner: 'human',
        actor_id: 'human',
      });
      await afterSave(section.locked ? '已解锁条款' : '已锁定条款');
      await options.onRefresh?.();
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  async function saveComment(text) {
    if (!commentFor || !text.trim() || busy) return;
    busy = true;
    try {
      await api('doc_edit', {
        key: data.key,
        path: doc.path,
        action: 'comment_add',
        anchor: commentFor,
        text: text.trim(),
        author: 'human',
      });
      commentFor = null;
      await afterSave('已添加批注');
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  async function compileContract() {
    if (busy) return;
    busy = true;
    try {
      const result = await api('doc_compile_contract', {
        key: data.key,
        path: doc.path,
        write: true,
      });
      notice =
        result.written === true
          ? `规则契约：${result.rule_count} 条规则 · 已写入 ${result.path}`
          : `规则契约：${result.rule_count} 条规则` +
            (result.diagnostics?.length
              ? ` · ${result.diagnostics.map((item) => item.code).join('、')}`
              : '');
      draw();
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  function requestDialog() {
    if (dialog) return dialog;
    dialog = el('dialog', 'prd-request-dialog');
    element.append(dialog);
    return dialog;
  }

  function openRequest(section) {
    requestAnchor = section.anchor;
    const dialog = requestDialog();
    const area = el('textarea', {
      className: 'prd-request-prompt',
      rows: 3,
      placeholder: '告诉 AI 要怎么改这一段…',
      'aria-label': '派单指令',
    });
    const submit = el('button', { type: 'submit', className: 'button' }, '发送派单');
    const cancel = btn('取消', () => dialog.close(), 'button secondary');
    const form = el(
      'form',
      'stack',
      el('h2', '', `⌘I 派单给 AI · [${section.anchor}] ${section.title}`),
      small('自动携带 anchor、digest 与 snippet，进入统一派单总线。'),
      area,
      box('actions', cancel, submit),
    );
    form.onsubmit = async (event) => {
      event.preventDefault();
      const prompt = area.value.trim();
      if (!prompt) return;
      busy = true;
      try {
        await api('workbench_action', {
          tool: 'workbench_requests',
          input: {
            action: 'create',
            scope: 'project',
            project_root: data.root,
            kind: 'doc',
            prompt,
            target: {
              file: doc.path,
              anchor: section.anchor,
              digest: outline.file_digest,
              snippet: (sections.get(section.anchor)?.content || section.title).slice(0, 2048),
              selectors: [],
            },
            source_plugin: 'pm-documents',
          },
        });
        dialog.close();
        showNotice('已向 Agent 派单，可在首页 Agent 任务查看');
        draw();
      } catch (e) {
        error = e.message;
      } finally {
        busy = false;
      }
    };
    dialog.replaceChildren(form);
    dialog.showModal();
    area.focus();
  }

  async function doUndo(redo = false) {
    if (busy) return;
    busy = true;
    try {
      const result = await api('doc_edit', {
        key: data.key,
        path: doc.path,
        action: redo ? 'redo' : 'undo',
        owner: 'human',
      });
      await afterSave(result.undone || result.redo ? (redo ? '已重做' : '已撤销') : '没有可撤销的人工修改');
      await options.onRefresh?.();
    } catch (e) {
      error = e.message;
      draw();
    } finally {
      busy = false;
    }
  }

  async function acceptGroup(groupId) {
    try {
      await api('doc_edit', { key: data.key, path: doc.path, action: 'accept_group', group_id: groupId });
      await afterSave('已采纳并清除审阅态');
    } catch (e) {
      error = e.message;
      draw();
    }
  }

  async function undoGroup(checkpoint) {
    try {
      await api('doc_edit', {
        key: data.key,
        path: doc.path,
        action: 'undo_group',
        group_id: checkpoint.group_id,
        actor_id: checkpoint.actor_id,
        owner: 'ai',
      });
      await afterSave('整轮撤回成功');
      await options.onRefresh?.();
    } catch (e) {
      error = e.message;
      draw();
    }
  }

  function sectionNode(section, index) {
    const full = sections.get(section.anchor) || {};
    const bodyText = bodyOf(full);
    const isEditing = editing?.anchor === section.anchor;
    const node = el('section', { className: 'prd-section' + (section.effective_locked ? ' prd-locked' : '') });
    node.id = 'doc-section-' + index;
    node.dataset.anchor = section.anchor;

    const head = el('div', 'prd-section-head');
    head.append(el('h2', 'prd-section-title', section.title));
    if (section.is_rule || section.explicit) {
      head.append(
        el(
          'span',
          'prd-rule-badge ' + (statusTone[section.rule_status] || ''),
          `[${section.anchor}]`,
        ),
      );
    }
    if (section.rule_status) {
      head.append(
        el('span', 'prd-rule-status ' + (statusTone[section.rule_status] || ''), statusLabel[section.rule_status] || section.rule_status),
      );
    }
    if (section.locked) head.append(el('span', 'prd-lock', '🔒 已锁定'));
    else if (section.effective_locked) head.append(el('span', 'prd-lock inherited', '🔒 含锁定内容'));
    if (section.comment_count > 0) head.append(el('span', 'prd-comment-count', `💬 ${section.comment_count}`));
    node.append(head);

    if (isEditing) {
      const area = el('textarea', { className: 'prd-editor', rows: 8, 'aria-label': '编辑本节正文' });
      area.value = editing.value;
      area.oninput = () => (editing.value = area.value);
      area.onkeydown = (event) => {
        if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
          event.preventDefault();
          saveEdit();
        }
      };
      area.onblur = () => saveEdit();
      const save = btn('保存', () => saveEdit(), 'button');
      const cancel = btn('取消', () => { editing = null; draw(); }, 'button secondary');
      cancel.onmousedown = (event) => event.preventDefault();
      node.append(area, box('prd-editor-actions', small('修改会自动保存'), box('actions', cancel, save)));
    } else {
      const article = markdown(bodyText);
      article.classList.add('prd-section-body');
      article.ondblclick = (event) => {
        if (event.target?.closest?.('table')) return;
        beginEdit(section);
      };
      // 双击 Markdown 表格单元格直接原地改值写回。
      for (const [tableIndex, table] of [...article.querySelectorAll('table')].entries()) {
        const rows = [...table.querySelectorAll('tr')];
        rows.forEach((tr, rowIndex) => {
          if (rowIndex === 0) return;
          [...tr.querySelectorAll('td')].forEach((td, columnIndex) => {
            td.classList.add('prd-cell');
            td.title = '双击改值';
            td.ondblclick = (event) => {
              event.stopPropagation();
              const input = el('input', { className: 'prd-cell-input', 'aria-label': '表格单元格' });
              input.value = td.textContent.trim();
              td.replaceChildren(input);
              input.focus();
              let done = false;
              const commit = async () => {
                if (done) return;
                done = true;
                try {
                  await api('doc_edit', {
                    key: data.key,
                    path: doc.path,
                    action: 'edit_table_cell',
                    anchor: section.anchor,
                    table_index: tableIndex,
                    row: rowIndex - 1,
                    column: columnIndex,
                    value: input.value,
                    expected_digest: outline.file_digest,
                    owner: 'human',
                    actor_id: 'human',
                  });
                  await afterSave('表格已保存');
                  await options.onRefresh?.();
                } catch (e) {
                  error = e.message;
                  draw();
                }
              };
              input.onblur = commit;
              input.onkeydown = (e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  commit();
                }
              };
            };
          });
        });
      }
      node.append(article);
    }

    const actions = box('prd-section-actions');
    actions.append(
      btn('编辑本节', () => beginEdit(section), 'link'),
      btn(section.locked ? '解锁条款' : '锁定条款', () => setLock(section), 'link'),
      btn('添加批注', () => { commentFor = commentFor === section.anchor ? null : section.anchor; draw(); }, 'link'),
      btn('⌘I 派单给 AI', () => openRequest(section), 'link'),
      btn('一键生成/更新规则契约', compileContract, 'link'),
    );
    node.append(actions);

    if (commentFor === section.anchor) {
      const input = el('textarea', { className: 'prd-comment-input', rows: 2, placeholder: '写下对这个章节的批注…', 'aria-label': '批注内容' });
      input.onkeydown = (event) => {
        if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
          event.preventDefault();
          saveComment(input.value);
        }
      };
      node.append(box('prd-comment-form', input, btn('保存批注', () => saveComment(input.value), 'button secondary')));
    }
    const sectionComments = comments.filter((c) => c.anchor === section.anchor);
    if (sectionComments.length) {
      node.append(
        el(
          'div',
          'prd-comments',
          sectionComments.map((comment) =>
            el('div', 'prd-comment ' + (comment.resolved ? 'resolved' : ''),
              el('strong', '', 'Comment Pin'),
              el('span', '', ' ' + comment.text),
              comment.resolved ? small('已解决') : null,
            ),
          ),
        ),
      );
    }
    node.onclick = () => (activeAnchor = section.anchor);
    return node;
  }

  function draw() {
    if (disposed) return;
    const previousScroll = scrollY;
    element.replaceChildren();
    if (error) {
      element.append(
        box('notice recovery', error, btn('重试', () => load(), 'link', 'refresh')),
      );
    }
    if (!outline) {
      if (!error) element.append(box('empty', '正在读取 PRD…'));
      return;
    }
    const toolbar = box(
      'prd-toolbar',
      el('strong', '', doc.title || doc.path),
      small('修改会自动保存'),
      box(
        'prd-toolbar-actions',
        btn('⌘Z 撤销', () => doUndo(false), 'button secondary'),
        btn('⇧⌘Z 重做', () => doUndo(true), 'button secondary'),
        btn('一键生成/更新规则契约', compileContract, 'button secondary'),
      ),
    );
    if (notice) toolbar.append(box('notice prd-notice', notice));
    element.append(toolbar);

    const toc = el('nav', { className: 'doc-toc prd-toc', 'aria-label': '文档目录' }, el('strong', 'doc-toc-title', '本页目录'));
    const main = box('prd-main');
    outline.sections.forEach((section, index) => {
      main.append(sectionNode(section, index));
      const link = el('a', { href: '#doc-section-' + index, className: 'doc-toc-link level-' + section.level }, section.title);
      if (selectedTocIndex === index) link.setAttribute('aria-current', 'true');
      link.onclick = (event) => {
        event.preventDefault();
        selectedTocIndex = index;
        activeAnchor = section.anchor;
        document.getElementById('doc-section-' + index)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
        for (const current of toc.querySelectorAll('.doc-toc-link')) current.removeAttribute('aria-current');
        link.setAttribute('aria-current', 'true');
      };
      toc.append(link);
    });
    element.append(el('div', 'doc-layout prd-layout', main, toc));

    // 从验收矩阵跳转：高亮并滚动到规则所在章节。
    if (options.route?.anchor) {
      const hit = [...main.querySelectorAll('.prd-section')].find(
        (node) => node.dataset.anchor === options.route.anchor,
      );
      if (hit) {
        hit.classList.add('prd-jump-target');
        window.setTimeout(() => hit.scrollIntoView({ behavior: 'smooth', block: 'start' }), 30);
      }
    }

    // AI 审阅浮条：未审阅的 AI group_id 检查点。
    const pending = (history.checkpoints || []).filter((cp) => cp.accepted !== true && cp.undone !== true);
    if (pending.length) {
      const cp = pending[pending.length - 1];
      const anchors = new Set(
        (history.entries || [])
          .filter((entry) => entry.group_id === cp.group_id)
          .flatMap((entry) => entry.anchors || []),
      );
      for (const node of main.querySelectorAll('.prd-section')) {
        if (anchors.has(node.dataset.anchor)) node.classList.add('prd-ai-review');
      }
      const accept = btn('采纳（清除审阅态）', () => acceptGroup(cp.group_id), 'button secondary');
      const undo = btn('整轮撤回', () => undoGroup(cp), 'button');
      if (cp.interrupted) {
        undo.disabled = true;
        undo.title = '该轮次中途被人工修改（interrupted），不能整轮撤回';
      }
      element.append(
        el(
          'div',
          'prd-review-bar',
          el('strong', '', `AI 审阅 · ${cp.group_id} · ${cp.steps?.length || 1} 步修改`),
          cp.interrupted ? small('该轮次中途被人类修改，已保护人类改动，整轮撤回不可用') : small('可采纳清除审阅态，或整轮撤回本轮 AI 改动。'),
          box('prd-review-actions', accept, undo),
        ),
      );
    }
    scrollTo(0, previousScroll);
  }

  function onKey(event) {
    if (disposed) return;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'i') {
      const target = event.target?.closest?.('.prd-section');
      const anchor = activeAnchor || target?.dataset?.anchor;
      if (!anchor) return;
      const section = outline?.sections?.find((item) => item.anchor === anchor);
      if (section) {
        event.preventDefault();
        openRequest(section);
      }
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'z') {
      if (event.target?.closest?.('textarea,input')) return;
      event.preventDefault();
      doUndo(event.shiftKey);
    }
  }
  document.addEventListener('keydown', onKey);

  if (outline) draw();
  load();
  return {
    element,
    dispose() {
      disposed = true;
      document.removeEventListener('keydown', onKey);
    },
  };
}

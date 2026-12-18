function download(blob, name) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
}
export function showExport({ data, row, cell, section, el, button, request, status }) {
  section.append(el('strong', row.title), el('p', '按当前尺寸重新载入所选画板，导出其初始状态。'));
  function add(format, title, basename) {
    section.append(
      button(title, async (e) => {
        const b = e.currentTarget;
        b.disabled = true;
        b.textContent = '正在生成…';
        try {
          download(
            await request('export', {
              id: row.id,
              size: [cell.w, cell.h],
              format,
              fingerprint: data.fingerprint,
            }),
            basename + '.' + format,
          );
        } catch (error) {
          status(error.message, true);
        } finally {
          b.disabled = false;
        }
        b.textContent = title;
      }),
    );
  }
  for (const format of ['png', 'pdf']) add(format, '下载 ' + format.toUpperCase(), row.title);
  section.append(
    el('strong', '全部画板'),
    el(
      'p',
      '演示文稿每张取一块画板的首屏。源码包包含目录中的网页、脚本、JSON 和静态资源，分享前请核对内容。',
    ),
  );
  add('pptx', '下载演示文稿（PPTX）', data.title);
  const files = Object.keys(data.hashes);
  const list = el('details');
  list.append(el('summary', '查看源码包中的 ' + files.length + ' 个文件'));
  const paths = el('ul');
  for (const file of files) paths.append(el('li', file));
  list.append(paths);
  section.append(list);
  add('zip', '下载交互原型和源码（ZIP）', data.title);
  section.append(
    button('下载标注记录', () =>
      download(
        new Blob([JSON.stringify(data.notes, null, 2)], { type: 'application/json' }),
        'feedback.json',
      ),
    ),
  );
}

import fs from 'node:fs';
import { crc32, deflateRawSync } from 'node:zlib';
import { asset, digest, ensure } from './catalog.mjs';

const maxBytes = 64 * 1024 * 1024;
// 有界的 UTF-8 ZIP，只生成常规文件，不解包用户输入。
function archive(files) {
  const locals = [],
    directory = [];
  let offset = 0;
  for (const [name, content] of files) {
    const filename = Buffer.from(name),
      bytes = Buffer.from(content);
    const compressed = deflateRawSync(bytes, { level: 3 });
    const header = Buffer.alloc(30);
    header.writeUInt32LE(0x04034b50);
    header.writeUInt16LE(20, 4);
    header.writeUInt16LE(0x800, 6);
    header.writeUInt16LE(8, 8);
    header.writeUInt16LE(33, 12);
    header.writeUInt32LE(crc32(bytes), 14);
    header.writeUInt32LE(compressed.length, 18);
    header.writeUInt32LE(bytes.length, 22);
    header.writeUInt16LE(filename.length, 26);
    const record = Buffer.alloc(46);
    record.writeUInt32LE(0x02014b50);
    record.writeUInt16LE(20, 4);
    header.copy(record, 6, 4, 30);
    record.writeUInt32LE(offset, 42);
    locals.push(header, filename, compressed);
    directory.push(record, filename);
    offset += header.length + filename.length + compressed.length;
  }
  const index = Buffer.concat(directory),
    end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50);
  end.writeUInt16LE(files.size, 8);
  end.writeUInt16LE(files.size, 10);
  end.writeUInt32LE(index.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, index, end]);
}
const escape = (text) =>
  text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

// ZIP 导出包专用：< 2 KiB 的无依赖声明式交互解释器（离线 file:// 可交互）。
const ZIP_INTERACTION = (() => {
  const code =
    "(function(){var d=document;d.addEventListener('click',function(e){var t=e.target&&e.target.closest?e.target.closest('[data-pm-goto],[data-pm-toggle],[data-pm-tab],[data-pm-toast]'):null;if(!t)return;var g=t.getAttribute('data-pm-goto');if(g){if(g==='#back'){history.back();return}if(/^[a-z0-9][a-z0-9._-]{0,80}\\.(html|htm)(\\?state=[\\w-]{1,64})?$/i.test(g)){e.preventDefault();location.href=new URL(g,location.href).href}return}var w=t.getAttribute('data-pm-toggle');if(w){var n=null;try{n=d.querySelector(w)}catch(_){}if(n){n.hidden=!n.hidden;t.setAttribute('aria-expanded',String(!n.hidden))}e.preventDefault();return}var b=t.getAttribute('data-pm-tab');if(b!==null){e.preventDefault();var h=t.closest('[data-pm-tab-group]');var ts=h?h.querySelectorAll('[data-pm-tab]'):d.querySelectorAll('[data-pm-tab]');for(var i=0;i<ts.length;i++)ts[i].setAttribute('aria-selected',String(ts[i].getAttribute('data-pm-tab')===b));var ps=d.querySelectorAll('[data-pm-tab-panel]');for(var j=0;j<ps.length;j++){if(!h||h.contains(ps[j])||!ps[j].getAttribute('data-pm-tab-group'))ps[j].hidden=ps[j].getAttribute('data-pm-tab-panel')!==b}return}var m=t.getAttribute('data-pm-toast');if(m!==null){var x=d.querySelector('[data-pm-toast-live]');if(!x){x=d.createElement('div');x.setAttribute('data-pm-toast-live','');x.style.cssText='position:fixed;left:50%;bottom:24px;transform:translateX(-50%);background:#111827;color:#fff;padding:8px 14px;border-radius:8px;font:14px system-ui;z-index:2147483647';d.documentElement.appendChild(x)}x.textContent=m;clearTimeout(x._t);x._t=setTimeout(function(){x.textContent=''},2200);e.preventDefault()} },true)})();";
  return '<script>' + code + '</script>';
})();
function withZipInteraction(content, file) {
  if (!/\.html?$/i.test(file)) return content;
  const text = content.toString('utf8');
  if (text.includes('data-pm-zip-interaction')) return content;
  const tag = ZIP_INTERACTION.replace('<script>', '<script data-pm-zip-interaction="1">');
  const at = text.toLowerCase().lastIndexOf('</body>');
  return Buffer.from(at < 0 ? text + tag : text.slice(0, at) + tag + text.slice(at), 'utf8');
}

export function prototypeArchive(root, state) {
  const files = new Map();
  let bytes = 0;
  for (const [file, hash] of Object.entries(state.hashes)) {
    const target = asset(root, file);
    bytes += fs.statSync(target).size;
    ensure(bytes <= maxBytes, '原型资源超过 64 MiB，请分模块导出');
    const content = fs.readFileSync(target);
    ensure(digest(content) === hash, '导出时原稿已变化，请刷新');
    files.set('prototype/' + file, withZipInteraction(content, file));
  }
  const links = state.boards.map((row) => {
    const href = 'prototype/' + encodeURIComponent(row.file) + (row.state ? '?state=' + row.state : '');
    return (
      '<a target="view" href="' +
      escape(href) +
      '" data-size="' +
      row.size.join(',') +
      '">' +
      escape(row.title) +
      '</a>'
    );
  });
  files.set(
    'index.html',
    '<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>' +
      escape(state.title) +
      '</title>' +
      '<style>*{box-sizing:border-box}body{margin:0;height:100vh;display:grid;grid-template-rows:auto 1fr;background:#f0f2f6;font:14px system-ui}nav{padding:10px;display:flex;gap:10px;overflow:auto;background:white}a{padding:6px 12px;text-decoration:none;color:#26395c;white-space:nowrap;border-radius:6px}a.current{color:white;background:#2356d5}main{position:relative;overflow:hidden}iframe{position:absolute;top:50%;left:50%;border:0;background:white}</style>' +
      '<nav>' +
      links.join('') +
      '</nav><main><iframe title="交互演示" name="view"></iframe></main>' +
      '<script>const frame=document.querySelector("iframe"),links=document.querySelectorAll("a");function fit(){frame.style.transform="translate(-50%,-50%) scale("+Math.min(1,frame.parentElement.clientWidth/frame.width,frame.parentElement.clientHeight/frame.height)+")"}for(const a of links)a.onclick=()=>{for(const b of links)b.classList.toggle("current",a===b);[frame.width,frame.height]=a.dataset.size.split(",");fit()};window.onresize=fit;links[0].click()</script></html>',
  );
  return { type: 'application/zip', bytes: archive(files) };
}

const base = 'http://schemas.openxmlformats.org/';
const ns =
  'xmlns:p="' +
  base +
  'presentationml/2006/main" xmlns:a="' +
  base +
  'drawingml/2006/main" xmlns:r="' +
  base +
  'officeDocument/2006/relationships"';
const group = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>';
function relations(pairs) {
  const rows = pairs.map(
    ([kind, target], i) =>
      '<Relationship Id="rId' +
      (i + 1) +
      '" Type="' +
      base +
      'officeDocument/2006/relationships/' +
      kind +
      '" Target="' +
      target +
      '"/>',
  );
  return (
    '<Relationships xmlns="' + base + 'package/2006/relationships">' + rows.join('') + '</Relationships>'
  );
}

// 截图等比放入 16:9 页面，不变形，不尝试把网页翻译成可编辑形状。
export async function presentation(boards, capture) {
  const files = new Map(),
    parts = [],
    ids = [],
    refs = [['slideMaster', 'slideMasters/slideMaster1.xml']];
  const width = 12192000,
    height = 6858000;
  let bytes = 0;
  function part(name, type, xml) {
    parts.push(
      '<Override PartName="/ppt/' +
        name +
        '.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.' +
        type +
        '+xml"/>',
    );
    files.set('ppt/' + name + '.xml', xml);
  }
  files.set('_rels/.rels', relations([['officeDocument', 'ppt/presentation.xml']]));
  part(
    'slideMasters/slideMaster1',
    'slideMaster',
    '<p:sldMaster ' +
      ns +
      '><p:cSld><p:spTree>' +
      group +
      '</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>',
  );
  files.set(
    'ppt/slideMasters/_rels/slideMaster1.xml.rels',
    relations([['slideLayout', '../slideLayouts/slideLayout1.xml']]),
  );
  part(
    'slideLayouts/slideLayout1',
    'slideLayout',
    '<p:sldLayout ' +
      ns +
      ' type="blank"><p:cSld name="Blank"><p:spTree>' +
      group +
      '</p:spTree></p:cSld></p:sldLayout>',
  );
  files.set(
    'ppt/slideLayouts/_rels/slideLayout1.xml.rels',
    relations([['slideMaster', '../slideMasters/slideMaster1.xml']]),
  );
  for (const [index, board] of boards.entries()) {
    const n = index + 1,
      [w, h] = board.size;
    const image = await capture(board);
    bytes += image.length;
    ensure(bytes <= maxBytes, '截图超过 64 MiB，请分模块导出');
    const scale = Math.min(width / w, height / h),
      cx = Math.round(w * scale),
      cy = Math.round(h * scale);
    const transform =
      '<a:xfrm><a:off x="' +
      Math.round((width - cx) / 2) +
      '" y="' +
      Math.round((height - cy) / 2) +
      '"/><a:ext cx="' +
      cx +
      '" cy="' +
      cy +
      '"/></a:xfrm>';
    const picture =
      '<p:pic><p:nvPicPr><p:cNvPr id="2" name="Screen ' +
      n +
      '"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>' +
      transform +
      '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>';
    files.set('ppt/media/image' + n + '.png', image);
    part(
      'slides/slide' + n,
      'slide',
      '<p:sld ' + ns + '><p:cSld><p:spTree>' + group + picture + '</p:spTree></p:cSld></p:sld>',
    );
    files.set(
      'ppt/slides/_rels/slide' + n + '.xml.rels',
      relations([
        ['slideLayout', '../slideLayouts/slideLayout1.xml'],
        ['image', '../media/image' + n + '.png'],
      ]),
    );
    ids.push('<p:sldId id="' + (255 + n) + '" r:id="rId' + (n + 1) + '"/>');
    refs.push(['slide', 'slides/slide' + n + '.xml']);
  }
  part(
    'presentation',
    'presentation.main',
    '<p:presentation ' +
      ns +
      '><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>' +
      ids.join('') +
      '</p:sldIdLst><p:sldSz cx="' +
      width +
      '" cy="' +
      height +
      '"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>',
  );
  files.set('ppt/_rels/presentation.xml.rels', relations(refs));
  files.set(
    '[Content_Types].xml',
    '<Types xmlns="' +
      base +
      'package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>' +
      parts.join('') +
      '</Types>',
  );
  return {
    type: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
    bytes: archive(files),
  };
}

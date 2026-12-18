// Same observable contract for the standalone sample and the registered Studio run.
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, writeFile, copyFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runBrowserVerification } from '../.agents/skills/pm-studio/scripts/verify-browser.mjs';

const open = { action: 'open', page: 'rooms', fixed_time_ms: Date.parse('2026-12-13T13:15:00+08:00'), timezone_id: 'Asia/Shanghai' };
const click = selector => ({ action: 'click', selector });
const fill = (selector, value) => ({ action: 'fill', selector, value });
const choose = (selector, value) => ({ action: 'select', selector, value });
const see = (id, selector, screenshot = false) => ({ action: 'observe', id, selector, screenshot });
const slot = '[data-slot="1-600"]';
const submit = click('#submit');
const download = { action: 'download', selector: '#export', id: 'csv' };
const tomorrow = [open, click('#next')];
const subject = '渠道, "华东" 周会';
const reserve = [...tomorrow, click(slot), fill('#topic',subject), choose('#end','660'), submit];
// Fixed clock and seed data make the entire export independently predictable.
const stamp = new Date(open.fixed_time_ms).toISOString();
const csv = rows => [String.fromCharCode(65279)+'预约ID,会议室,预约人,日期,开始时间,结束时间,会议主题,状态,创建时间,取消时间',
  ...rows.map(row => [row,stamp,row.endsWith('已取消') ? stamp : ''].join(','))].join(String.fromCharCode(13,10));
const cancelledCsv = csv([
  'R1009,白露,郭一鸣,2026-12-14,08:30,09:30,"项目晨会",生效中',
  'R1016,白露,林知夏,2026-12-14,10:00,11:00,"渠道, ""华东"" 周会",已取消',
  'R1012,白露,赵清,2026-12-14,13:00,14:00,"用户访谈",生效中',
  'R1014,白露,林知夏,2026-12-14,16:30,18:00,"增长方案讨论",生效中',
]);
const filteredCsv = csv([
  'R1001,远山,陈思远,2026-12-13,09:30,11:00,"产品设计评审",生效中',
  'R1004,远山,林知夏,2026-12-13,14:00,15:30,"版本规划会",生效中',
  'R1008,远山,陈思远,2026-12-14,09:30,11:00,"产品设计评审",生效中',
  'R1011,远山,林知夏,2026-12-14,14:00,15:30,"跨组需求同步",生效中',
]);
const items = [
  ['find','同一时间横向比较房间，原时刻已失效',
    [open, see('rooms','#columns>div'),see('late','[data-slot="0-480"]'),see('free','.free'),see('option','[data-slot="1-840"]',true)],
    [['/rooms/count',3],['/late/enabled',false],['/free/count',30],['/option/in_viewport',true],['/option/enabled',true]]],
  ['expired','重新选择过去时刻，提交被拒且数量不变',
    [open,click('#create'),fill('#topic','过期会议'),choose('#start','480'),submit,see('rejection','#error'),see('mine','#count')],
    [['/rejection/text','开始时间已过，请选择未来时段。'],['/mine/text','3']]],
  ['book','预约后核对日程和我的预约',
    [...reserve,see('mine','#mine'),see('event',slot,true)],
    [['/event/text',subject,'contains'],['/event/text','10:00 – 11:00','contains'],['/mine/text',subject,'contains']]],
  ['limit','在无其他预约的同一空档，拒绝四个半小时，改为四小时后成功',
    [...tomorrow,click('#next'),click(slot),fill('#topic',subject),choose('#end','870'),submit,see('rejection','#error'),see('before','#count'),
      choose('#end','840'),submit,see('event',slot),see('count','#count')],
    [['/rejection/text','4 小时','contains'],['/before/text','3'],['/event/text',subject,'contains'],['/event/text','10:00 – 14:00','contains'],['/count/text','4']]],
  ['adjacent','同房前一场 11 点结束，下一场从 11 点开始可提交',
    [...tomorrow,click('[data-slot="0-660"]'),fill('#topic',subject),submit,see('next','[data-slot="0-660"]'),see('previous','[data-slot="0-570"]')],
    [['/next/text',subject,'contains'],['/next/text','11:00 – 11:30','contains'],['/previous/text','09:30 – 11:00','contains']]],
  ['conflict','空主题、超时及重叠均不写入，保留可修正的内容',
    [...tomorrow,click(slot),see('dialog','#topic',true),submit,see('required','#error'),fill('#topic',subject),choose('#end','870'),submit,see('limit','#error'),choose('#room','0'),choose('#end','660'),submit,see('conflict','#error',true),see('draft','#topic'),see('mine','#count')],
    [['/required/text','请填写','contains'],['/limit/text','4 小时','contains'],['/conflict/text','时段冲突','contains'],['/draft/value',subject],['/mine/text','3']]],
  ['cancel','放弃确认再取消同一条预约，释放原时段，导出保留该记录',
    [...reserve,click(slot),submit,see('confirm','#heading',true),click('#back'),see('kept',slot),click(slot),submit,submit,see('released',slot,true),see('mine','#count'),click('#admin'),choose('#filter','1'),fill('#from','2026-12-14'),see('list','tbody',true),download],
    [['/confirm/text','确认取消这场会议？'],['/kept/text',subject,'contains'],['/released/attributes/class','free','contains'],['/mine/text','3'],['/list/text',subject,'contains'],['/csv/text',cancelledCsv]]],
  ['other','他人预约只读且成员没有导出入口',
    [open,click('[data-slot="1-780"]'),see('details','#detail',true),see('button','#submit'),click('#back'),see('owner','[data-slot="1-780"]'),see('download','#export')],
    [['/details/text','赵清','contains'],['/button/visible',false],['/owner/text','用户访谈','contains'],['/download/visible',false]]],
  ['export','管理员全量与房间筛选后下载',
    [open,click('#admin'),see('action','#export'),see('all','tbody tr',true),choose('#filter','0'),see('filtered','tbody tr'),download],
    [['/action/text','导出 CSV'],['/action/visible',true],['/all/count',15],['/filtered/count',4],['/csv/text',filteredCsv],['/csv/filename','bookings-2026-12-13.csv']]],
  ['invalid','没有结果和日期颠倒时禁止导出，重置后恢复全部',
    [open,click('#admin'),fill('#from','2026-12-20'),see('empty','#empty'),see('none','#export'),fill('#to','2026-12-14'),see('error','#empty',true),see('disabled','#export'),click('#clear'),see('reset','tbody tr')],
    [['/empty/text','没有匹配记录','contains'],['/none/enabled',false],['/error/text','开始日期不能晚于结束日期。'],['/disabled/enabled',false],['/reset/count',15]]],
  ['keyboard','按回车打开预约，焦点进入主题，按 Escape 返回原格',
    [...tomorrow,{action:'press',selector:slot,key:'Enter'},see('title','#topic'),{action:'press',selector:'#topic',key:'Escape'},see('restored',slot)],
    [['/title/focused',true],['/restored/focused',true]],'accessibility'],
  ['content','对照容量、地点和设备',[open,see('room','#columns>div:nth-child(3)')],
    [['/room/text','8 人','contains'],['/room/text','白板','contains'],['/room/text','305','contains']],'business_content'],
  ['layout','核验桌面视口宽度',[open],[['/measured',1]],'layout'],
];
const cases = items.map(([id,procedure,steps,expected,check='browser_interaction'])=>{
  const assertions=expected.map(([pointer,value,operator='equal'],i)=>({id:'result-'+i,pointer,operator,operand:{kind:'literal',value}}));
  return {id,procedure,check,steps,assertions,expected:Object.fromEntries(assertions.map(a=>[a.id,true])),covers:['page:rooms']};
});
if(process.argv.includes('--cases')) {
  console.log(JSON.stringify(cases));
} else {
  const repo=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
  const base=path.join(repo,'.tmp/booking-eval');
  await mkdir(base,{recursive:true});
  const root=await mkdtemp(path.join(base,'run-'));
  const hash=data=>createHash('sha256').update(data).digest('hex');
  const file_digests={};
  await mkdir(path.join(root,'artifacts'));
  for(const file of ['booking.js','canvas.json','index.html','rules.json','style.css']) {
    const target='artifacts/'+file;
    await copyFile(path.join(repo,'examples/room-booking',file),path.join(root,target));
    file_digests[target]=hash(await readFile(path.join(root,target)));
  }
  const manifest={schema_version:3,kind:'prototype',id:'schedule',path:'artifacts/index.html',file_digests,
    artifact_digest:hash(JSON.stringify(file_digests)),verification_digest:hash(JSON.stringify(cases)),verification_cases:cases,
    prototype_pages:{},prototype_plan:{pages:[{id:'rooms'}],viewports:[{id:'desktop',width:1920,height:1080}]}};
  await writeFile(path.join(root,'manifest.json'),JSON.stringify(manifest));
  for(const check of new Set(cases.map(c=>c.check))) {
    const {report,errors,failures}=await runBrowserVerification({root,manifestPath:'manifest.json',outputDir:'artifacts/'+check,check,playwrightModule:process.env.PM_STUDIO_PLAYWRIGHT,channel:process.env.PM_STUDIO_BROWSER||'chromium'});
    console.log(check,report.status,path.join(root,report.evidence[0]));
    if(report.status!=='passed') {console.error({failures,errors:errors.filter(row=>row.errors.length)});process.exitCode=1;}
  }
}

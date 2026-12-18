'use strict';
const $ = selector => document.querySelector(selector);
const rooms = [
  ['远山','3F · 301','20 人 · 投影仪 / 白板 / 视频会议','#d7e6ff','#416ecb','M0 38 16 15 31 32 40 20 60 44V60H0Z'],
  ['白露','3F · 305','8 人 · 白板 / 电视','#d5f0eb','#228577','M0 28Q15 14 30 28T60 28V60H0Z'],
  ['落日','2F · 201','4 人 · 白板','#ffead8','#db733e','M0 38Q20 40 30 35T60 31V60H0Z']
];
const me = '林知夏';
const pad = n => String(n).padStart(2,'0');
const dayKey = d => [d.getFullYear(),pad(d.getMonth()+1),pad(d.getDate())].join('-');
const today = () => dayKey(new Date());
const dateAt = (day, minutes=720) => new Date(day+'T00:00:00').getTime()+minutes*60000;
const shift = (day,n) => { const d=new Date(dateAt(day)); d.setDate(d.getDate()+n); return dayKey(d); };
const time = m => pad(Math.floor(m/60))+':'+pad(m%60);
const range = b => time(b.start)+' – '+time(b.end);
const pretty = day => new Date(dateAt(day)).toLocaleDateString('zh-CN',{month:'long',day:'numeric',weekday:'short'});
const ticks = Array.from({length:24},(_,i)=>480+30*i);
const bookings = [];
let admin=false, selected=shift(today(),dateAt(today(),1170)<=Date.now()?1:0), month=selected.slice(0,7);
let active, timer;
function add(day,room,start,end,title,owner,removed=false) {
  const now=new Date().toISOString();
  bookings.push({id:'R'+(1001+bookings.length),day,room,start,end,title,owner,created:now,cancelled:removed?now:''});
}
for (const offset of [0,1]) {
  const day=shift(today(),offset);
  add(day,0,570,660,'产品设计评审','陈思远');
  add(day,1,510,570,'项目晨会','郭一鸣');
  add(day,2,660,720,'实习生面试','陆安');
  add(day,0,840,930,offset?'跨组需求同步':'版本规划会',me);
  add(day,1,780,840,'用户访谈','赵清');
  add(day,2,900,960,'一对一沟通','郑晓文');
  add(day,1,990,1080,'增长方案讨论',offset?me:'周可');
}
add(today(),1,690,720,'周报同步','陈思远',true);
const available = (day,room,start,end) => rooms[room] && ticks.includes(start) && Number.isInteger(end/30)
  && end>start && end<=1200 && end-start<=240 && dateAt(day,start)>Date.now()
  && !bookings.some(b=>!b.cancelled && b.room===room && b.day===day && start<b.end && b.start<end);
const canCancel = b => !admin && b.owner===me && !b.cancelled && dateAt(b.day,b.start)>Date.now();
function node(tag,text,cls='') {
  const el=document.createElement(tag); el.className=cls; el.textContent=text; return el;
}
function notify(text) {
  clearTimeout(timer); $('#notice').textContent=text;
  timer=setTimeout(()=>{ $('#notice').textContent=''; },3000);
}
function selectDay(day) {
  if(day<today()) return;
  selected=day; month=day.slice(0,7); render();
}
function calendar() {
  const [year,m]=month.split('-').map(Number);
  $('#month').textContent=year+' 年 '+m+' 月';
  $('#lastMonth').disabled=month<=today().slice(0,7);
  const days=$('#days');
  days.replaceChildren(...[...'一二三四五六日'].map(d=>node('span',d)));
  for(let i=1;i<=new Date(year,m,0).getDate();i++) {
    const day=month+'-'+pad(i), btn=node('button',i);
    if(i===1) btn.style.gridColumn=(new Date(year,m-1,1).getDay()||7);
    btn.disabled=day<today(); btn.setAttribute('aria-label',day);
    btn.setAttribute('aria-pressed',day===selected);
    if(day===today()) btn.setAttribute('aria-current','date');
    btn.onclick=()=>selectDay(day); days.append(btn);
  }
}
function render() {
  $('#date').textContent=pretty(selected); $('#prev').disabled=selected<=today();
  calendar();
  const slots=$('#slots'); slots.replaceChildren();
  ticks.forEach((min,i)=>{
    if(i%2===0) {
      const label=node('time',time(min)); label.style.gridArea=(i+1)+' / 1';slots.append(label);
    }
    rooms.forEach(([name],room)=>{
      const booking=bookings.find(b=>b.day===selected && b.room===room && !b.cancelled && b.start<=min && b.end>min);
      if(booking && booking.start!==min) return;
      const past=dateAt(selected,min)<=Date.now();
      const btn=node('button','');
      btn.style.gridColumn=room+2; btn.style.gridRow=(i+1)+' / span '+(booking?(booking.end-min)/30:1);
      btn.dataset.slot=room+'-'+min;
      if(booking) {
        const mine=booking.owner===me;
        btn.className='event'+(mine?' own':'')+(booking.end-min===30?' short':'');
        btn.append(node('b',booking.title),node('span',range(booking)+' · '+(mine?'我':booking.owner)));
        btn.title=name+' · '+booking.title+' · '+range(booking)+' · '+booking.owner;
        btn.onclick=()=>details(booking);
      } else {
        btn.className='cell'+(i%2?' hour':'')+(past?' past':' free');
        btn.disabled=past; btn.title=name+' '+time(min)+(past?' 已过':' 可预约');
        if(!past) btn.textContent='＋ '+time(min)+' 预约';
        btn.onclick=()=>create(room,min);
      }
      btn.setAttribute('aria-label',btn.title); slots.append(btn);
    });
  });
  const position=(Date.now()-dateAt(selected,480))/43200000;
  if(position>0 && position<1) {
    const line=node('div','','now'); line.style.top=position*100+'%';slots.append(line);
  }
  const mine=bookings.filter(canCancel).sort((a,b)=>dateAt(a.day,a.start)-dateAt(b.day,b.start));
  $('#count').textContent=mine.length; $('#mine').replaceChildren();
  for(const b of mine) {
    const btn=node('button','');
    btn.append(node('span',pretty(b.day)+' · '+range(b)),node('b',b.title),node('small',rooms[b.room][0]+' · '+rooms[b.room][1]));
    btn.onclick=()=>details(b);$('#mine').append(btn);
  }
  if(!mine.length) $('#mine').append(node('p','暂无待开始的预约，点击日程空档即可新建。'));
}
function show(b) {
  active=b;
  $('#error').textContent=''; $('#detail').textContent=''; $('#notice').textContent='';
  $('#context').textContent=pretty(b?b.day:selected);
  $('#fields').hidden=!!b;
  $('#back').textContent='返回'; $('#submit').hidden=false; $('#submit').classList.remove('danger');
  $('dialog').showModal();
}
function create(room,start) {
  if(admin || !available(selected,room,start,start+30)) {render();notify('该时段已不可用，请重新选择。');return;}
  show(null); $('#heading').textContent='新建预约'; $('#submit').textContent='确认预约';
  $('#room').value=room; $('#start').value=start; $('#end').value=start+30;
  $('#topic').value=''; $('#topic').focus();
}
function details(b) {
  show(b); $('#heading').textContent='预约详情';
  $('#detail').textContent=[b.title,rooms[b.room][0]+' · '+rooms[b.room][1],range(b)+' · '+b.owner].join(String.fromCharCode(10));
  $('#submit').hidden=!canCancel(b); $('#submit').textContent='取消预约'; $('#back').focus();
}
$('#form').onsubmit=e=>{
  e.preventDefault(); if(admin) return;
  if(active) {
    if(!canCancel(active)) {$('#error').textContent='只能取消自己尚未开始的预约。';return;}
    if(!$('#submit').classList.contains('danger')) {
      $('#heading').textContent='确认取消这场会议？'; $('#back').textContent='保留预约';
      $('#context').textContent=pretty(active.day)+' · 取消后该时段将立即释放';
      $('#submit').textContent='确认取消';$('#submit').classList.add('danger');$('#back').focus();return;
    }
    active.cancelled=new Date().toISOString(); selected=active.day; month=selected.slice(0,7);notify('预约已取消，时段已释放');
  } else {
    const room=Number($('#room').value), start=Number($('#start').value), end=Number($('#end').value), title=$('#topic').value.trim();
    if(!title || title.length>60) {$('#error').textContent='请填写 1 至 60 个字符的会议主题。';$('#topic').focus();return;}
    if(end<=start || end-start>240) {$('#error').textContent='预约时长应为 30 分钟至 4 小时。';return;}
    if(dateAt(selected,start)<=Date.now()) {$('#error').textContent='开始时间已过，请选择未来时段。';return;}
    if(!available(selected,room,start,end)) {$('#error').textContent='时段冲突，请更换时间或会议室。';return;}
    add(selected,room,start,end,title,me); notify('预约成功 · '+rooms[room][0]+' '+time(start));
  }
  const slot=active?active.room+'-'+active.start:$('#room').value+'-'+$('#start').value;
  $('dialog').close();render(); $('[data-slot="'+slot+'"]')?.focus();
};
$('#close').onclick=$('#back').onclick=()=>$('dialog').close();
$('#start').onchange=()=>{ $('#end').value=Number($('#start').value)+30; };
$('#create').onclick=()=>{
  const first=$('.free');
  if(first) first.click(); else notify('当天暂无可预约时段，请选择其他日期。');
};
$('#today').onclick=()=>selectDay(today());
$('#prev').onclick=()=>selectDay(shift(selected,-1));
$('#next').onclick=()=>selectDay(shift(selected,1));
for(const [id,delta] of [['#lastMonth',-1],['#nextMonth',1]]) $(id).onclick=()=>{
  const d=new Date(dateAt(month+'-01'));d.setMonth(d.getMonth()+delta);month=dayKey(d).slice(0,7);calendar();
};
$('#columns').append(node('small','时间'));
rooms.forEach(([name,location,features,light,dark,shape],i)=>{
  const col=node('div','');
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('viewBox','0 0 60 60'); svg.setAttribute('aria-hidden','true'); svg.style.borderRadius='11px';
  for(const [tag,attrs] of [['rect',{width:60,height:60,fill:light}],['circle',{cx:37,cy:22,r:10,fill:'white'}],['path',{d:shape,fill:dark}],['path',{d:'M0 40Q19 32 29 43T60 40V60H0Z',fill:'white',opacity:0.32}]]) {
    const part=document.createElementNS(svg.namespaceURI,tag);
    for(const [key,value] of Object.entries(attrs)) part.setAttribute(key,value);
    svg.append(part);
  }
  const title=node('b',name); title.append(node('span',location));col.append(svg,title,node('small',features));$('#columns').append(col);
  for(const id of ['#room','#filter']) $(id).add(new Option(name+' · '+location,i));
});
for(const min of ticks) {
  $('#start').add(new Option(time(min),min)); $('#end').add(new Option(time(min+30),min+30));
}
function filtered() {
  const from=$('#from').value, to=$('#to').value, room=$('#filter').value;
  if(!admin || (from && to && from>to)) return null;
  return bookings.filter(b=>(!from || from<=b.day) && (!to || b.day<=to) && (!room || b.room===Number(room)))
    .sort((a,b)=>dateAt(a.day,a.start)-dateAt(b.day,b.start));
}
const statusOf=b=>b.cancelled?'已取消':'生效中';
function records() {
  const list=filtered();
  $('tbody').replaceChildren();
  $('#empty').textContent=list===null?'开始日期不能晚于结束日期。':list.length?'':'没有匹配记录，请重置筛选。';
  $('#total').textContent=list?'共 '+list.length+' 条记录':'';
  $('#export').disabled=!list?.length;
  for(const b of list||[]) {
    const row=node('tr','',b.cancelled?'cancelled':'');
    for(const value of [b.title,rooms[b.room][0],b.owner,b.day,range(b),statusOf(b),b.id]) row.append(node('td',value));
    $('tbody').append(row);
  }
}
for(const id of ['#from','#to','#filter']) $(id).onchange=records;
$('#clear').onclick=()=>{ $('#from').value=$('#to').value=$('#filter').value='';records(); };
$('#export').onclick=()=>{
  const rows=filtered(); if(!rows?.length) return;
  const lines=['预约ID,会议室,预约人,日期,开始时间,结束时间,会议主题,状态,创建时间,取消时间'];
  for(const b of rows) {
    const title=/^[=+@-]/.test(b.title)?"'"+b.title:b.title;
    lines.push([b.id,rooms[b.room][0],b.owner,b.day,time(b.start),time(b.end),'"'+title.replaceAll('"','""')+'"',statusOf(b),b.created,b.cancelled].join(','));
  }
  const url=URL.createObjectURL(new Blob([String.fromCharCode(65279)+lines.join(String.fromCharCode(13,10))],{type:'text/csv;charset=utf-8'}));
  const link=node('a','');link.href=url;link.download='bookings-'+today()+'.csv';link.click();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
};
function switchRole(asAdmin) {
  admin=asAdmin;
  $('#notice').textContent='';
  $('#admin').setAttribute('aria-pressed',admin); $('#member').setAttribute('aria-pressed',!admin);
  $('#records').hidden=!admin; $('#schedule').hidden=admin;
  $('#identity').textContent=admin?'程岩':me; $('#avatar').textContent=$('#identity').textContent[0];
  if(admin) records(); else render();
}
$('#admin').onclick=()=>switchRole(true);
$('#member').onclick=()=>switchRole(false);
render();

// 可复现的画板入口。每个窗口仍由同一套预约规则和事件驱动。
const scene = new URLSearchParams(location.search).get('state');
if (scene === 'create' || scene === 'cancel') {
  selectDay(shift(today(), 1));
  if (scene === 'create') {
    create(1, 600);
    $('#topic').value = '渠道周会';
  } else {
    details(bookings.find(item => item.day === selected && item.owner === me && canCancel(item)));
    $('#form').requestSubmit();
  }
} else if (scene === 'records') switchRole(true);

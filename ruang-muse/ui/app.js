'use strict';
const $ = id => document.getElementById(id);
const invoke = request => window.__TAURI__.core.invoke('panel', { request });
const slots = [1,2,3,4,5];
let current, dirty = false, pending = false;
let activeRoom=null;
let activeSlot=null;
const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
};
function notice(text, error = false) {
  if(activeSlot){
    $('profileNotice').textContent=text;
    $('profileNotice').className=error?'error':'';
    if(!error)return;
  }
  $('notice').textContent = text;
  $('notice').className = error ? 'error' : '';
  $('notice').hidden = !text;
}
function chooseView(view) {
  document.querySelectorAll('main section').forEach(el => el.hidden = el.id !== view);
  document.querySelectorAll('nav button').forEach(el => {
    if (el.dataset.view === view) el.setAttribute('aria-current','page');
    else el.removeAttribute('aria-current');
  });
  notice('');
}
document.querySelectorAll('nav button').forEach(el => el.onclick = () => chooseView(el.dataset.view));
for (const i of slots) {
  const line = element('div', '', 'slot');
  const label = element('label');
  const input = element('input');
  input.type = 'checkbox';
  input.id = 'slot' + i;
  const desc = element('span');
  const title = element('span','Akun ' + i);
  title.id='name'+i;
  desc.append(title);
  const info = element('small','Belum dibuka');
  info.id = 'info' + i;
  desc.append(info);
  label.append(input,desc);
  const open = element('button','Buka');
  open.id = 'open' + i;
  open.onclick = () => showProfile(i);
  line.append(label,open);
  $('slots').append(line);
  const rename=element('details','','rename');
  const edit=element('input');
  edit.maxLength=30;
  edit.setAttribute('aria-label','Nama akun '+i);
  const save=element('button','Simpan');
  save.onclick=async ()=>{
    await run({action:'rename',slot:i,name:edit.value},'Nama akun diperbarui.');
    rename.open=false;
  };
  rename.append(element('summary','Ubah nama'),edit,save);
  $('slots').append(rename);
}
function plan() {
  const selected=slots.filter(i=>$('slot'+i).checked);
  const moderator=Number($('moderator').value);
  if(['discussion','relay'].includes($('workflow').value) && selected.includes(moderator)){
    selected.splice(selected.indexOf(moderator),1);
    selected.push(moderator);
  }
  return { workflow:$('workflow').value, delay:Number($('delay').value),preset:$('preset').value.trim(),hq_room:activeRoom,
    by_quota:$('byQuota').checked,limit:Number($('limit').value),
    topic:$('topic').value.trim(), slots:selected,
    time:$('time').value, debate:$('debate').checked, daily:$('daily').checked, live:$('mode').value === 'live' };
}
function form(data) {
  activeRoom=data.hq_room;

  $('byQuota').checked=data.by_quota;
  $('limit').value=data.limit;
  $('workflow').value=data.workflow;
  $('delay').value=data.delay;
  $('preset').value=data.preset;
  $('topic').value = data.topic;
  $('time').value = data.time;
  $('daily').checked = data.daily;
  $('debate').checked = data.debate;
  $('mode').value = data.live ? 'live' : 'demo';
  for (const i of slots) $('slot'+i).checked = data.slots.includes(i);
  $('moderator').replaceChildren(...data.slots.map(seat));
  $('moderator').value=['discussion','relay'].includes(data.workflow)?String(data.slots.at(-1)||''):'';
}
function preview() {
  const p = plan();
  const n = p.slots.length;
  const discussion=p.workflow==='discussion';
  const relay=p.workflow==='relay';
  const queue=p.workflow==='queue';
  const steps = queue ? p.topic.split('\n').filter(s=>s.trim()).length : discussion && p.debate && n > 2 ? 2*n-1 : n;
  $('steps').textContent = n < (discussion||relay?2:1) ? 'Pilih akun' : steps + ' giliran';
  $('roleHint').textContent=relay?'Setiap akun membaca jawaban sebelumnya. Akun terakhir merangkum.':discussion?'Pilih 2–5 akun. Akun terakhir menjadi moderator.':'Pilih akun tujuan.';
  $('topicLabel').textContent=queue?'Satu prompt per baris, maksimal 30':discussion||relay?'Topik':'Pesan untuk semua akun';
  $('topic').placeholder=queue?'Prompt pertama\nPrompt kedua':discussion||relay?'Apa yang ingin dibahas?':'Tulis satu pesan';
  $('quotaOptions').hidden=!queue;
  const moderator=$('moderator');
  const available=p.slots.slice().sort((a,b)=>a-b);
  if([...moderator.options].map(o=>Number(o.value)).join()!==available.join() ||
      [...moderator.options].some(o=>o.textContent!==slotName(Number(o.value)))){
    moderator.replaceChildren(...available.map(seat));
  }
  moderator.value=discussion||relay?String(p.slots.at(-1)||''):'';
  moderator.disabled=n<2;
  $('moderatorLabel').hidden=!discussion&&!relay;
  $('debateLabel').hidden=!discussion;
  $('start').textContent = p.live ? 'Kirim ke Muse' : 'Mulai simulasi';
  $('note').textContent = (p.live ? 'Pastikan tiap akun benar. Pesan dan jawaban diteruskan antar akun.' : 'Latihan tanpa mengirim pesan ke akun Muse.')+(activeRoom?' Hasil masuk ke HQ · '+activeRoom+'.':'');
  $('detach').hidden=!activeRoom;
  for (const i of slots) {
    const role = !p.slots.includes(i) ? 'Tidak ikut' : !discussion&&!relay ? 'Tujuan' : p.slots.at(-1) === i ? 'Moderator' : 'Peserta';
    $('info'+i).textContent = role + (current?.connected.includes(i) ? ' · Diperiksa' : '');
    $('open'+i).textContent = current?.opened.includes(i) ? 'Lihat' : 'Buka';
  }
}
$('room').addEventListener('input',()=>{dirty=true;preview();});
function record(run, latest) {
  const section = element('details');
  section.open = latest;
  const labels={discussion:'Diskusi',broadcast:'Broadcast',queue:'Antrean',relay:'Estafet'};
  section.append(element('summary',run.started+' · '+(run.live?'Muse':'Simulasi')+' · '+labels[run.workflow]+' · '+run.topic));
  for (const reply of run.replies) {
    const body = element('div','','reply');
    body.append(element('strong',reply.stage+' · Akun '+reply.slot),document.createTextNode(reply.text));
    section.append(body);
  }
  if (!latest) section.append(element('p',run.outcome));
  return section;
}
function render(data) {
  const previous = current;
  current = data;
  for(const slot of slots){
    $('profile'+slot).setAttribute('aria-pressed',String(slot===activeSlot));
    if(!previous || previous.proxies[slot-1]!==data.proxies[slot-1]) $('proxy'+slot).value=data.proxies[slot-1];
  }
  renderHQ(data,previous);
  renderMonitor(data,previous);
  $('restore').disabled=!data.backup || data.running || data.plan.daily;
  if(!previous || JSON.stringify(previous.spaces)!==JSON.stringify(data.spaces) || JSON.stringify(previous.opened)!==JSON.stringify(data.opened)) {
    $('spaceList').replaceChildren(...data.spaces.map((url,index)=>{
      const row=element('div','','spaceRow');
      const target=element('select');
      target.setAttribute('aria-label','Akun tujuan');
      for(const i of data.opened) {
        const option=element('option','Akun '+i);
        option.value=i;
        target.append(option);
      }
      const open=element('button','Buka');
      open.disabled=!data.opened.length;
      open.onclick=()=>showProfile(Number(target.value),index);
      const remove=element('button','Hapus');
      remove.onclick=()=>run({action:'remove_space',index},'Tautan dihapus.');
      row.append(element('span',url),target,open,remove);
      return row;
    }));
  }
  if (!previous || JSON.stringify(previous.names)!==JSON.stringify(data.names)) {
    for(const i of slots) $('name'+i).textContent=data.names[i-1] || 'Akun '+i;
  }
  if (!previous || JSON.stringify(previous.presets)!==JSON.stringify(data.presets)){
    $('presets').replaceChildren(...data.presets.map(s=>element('option',s.slice(0,40))));
    $('applyPreset').disabled=$('dropPreset').disabled=!data.presets.length;
  }
  if (!dirty && (!previous || JSON.stringify(previous.plan) !== JSON.stringify(data.plan))) form(data.plan);
  $('clock').textContent = data.time + ' WIB';
  if (data.error) notice(data.error,true);
  $('botStatus').textContent = data.botStatus || 'Bot belum terhubung';
  $('connect').hidden = data.bot;
  $('disconnect').hidden = !data.bot;
  $('token').disabled = $('owner').disabled = data.bot;
  $('stop').hidden = !data.running && !data.plan.daily;
  $('start').disabled = $('save').disabled = data.running;
  $('footer').textContent = (data.plan.daily ? 'Jadwal aktif setiap hari pukul '+data.plan.time+' WIB. ' : '')+'Jadwal dan bot berjalan selama aplikasi terbuka.';
  preview();
  if (previous && JSON.stringify(previous.history) === JSON.stringify(data.history)) return;
  const last = data.history[0];
  $('status').textContent = last ? last.outcome : '';
  $('latest').replaceChildren(last ? record(last,true) : element('p','Belum ada diskusi.'));
  $('records').replaceChildren(...(last ? data.history.map(r => record(r,false)) : [element('p','Belum ada diskusi.')]));
}
async function run(request, message) {
  if (pending) {
    if(request.action!=='status') notice('Tunggu sebentar, perintah sebelumnya masih berjalan.',true);
    return;
  }
  pending = true;
  try {
    const data = await invoke(request);
    if (['open','open_space'].includes(request.action)) {
      activeSlot=request.slot;
      $('profileBar').hidden=false;
      document.body.classList.add('viewing');
    }
    if(['hide_profiles','close_profile'].includes(request.action)){
      activeSlot=null;
      $('profileBar').hidden=true;
      document.body.classList.remove('viewing');
    }
    if (['save','stop','restore'].includes(request.action)) { dirty=false; form(data.plan); }
    render(data);
    if (message) notice(message);
    if (request.action==='connect') $('token').value='';
    if(request.action==='save_space') $('spaceUrl').value='';
    return true;
  } catch (error) {
    notice(typeof error==='string'?error:'Perintah tidak dapat dijalankan.',true);
  } finally {pending=false;}
}
$('save').onclick=()=>run({action:'save',plan:plan()},'Rencana disimpan. Telegram menggunakan rencana ini.');
function showProfile(slot,index){
  return run(index===undefined?{action:'open',slot}:{action:'open_space',slot,index},
    'Akun '+slot+' · Login jika diperlukan. Buka chat kosong lalu pilih Periksa chat.');
}
$('returnPanel').onclick=()=>run({action:'hide_profiles'},'');
$('checkProfile').onclick=()=>run({action:'check',slot:activeSlot},'Chat kosong terdeteksi. Pastikan akun yang benar.');
$('closeProfile').onclick=()=>run({action:'close_profile',slot:activeSlot},'Sesi ditutup. Profil login tetap tersimpan.');
for(const i of slots){
  const switcher=element('button','Akun '+i);
  switcher.id='profile'+i;
  switcher.onclick=()=>showProfile(i);
  $('profileSwitcher').append(switcher);
  const row=element('div','','proxyRow');
  const name=element('label','Akun '+i);
  const endpoint=element('input');
  endpoint.id='proxy'+i;
  endpoint.placeholder='Koneksi Windows';
  endpoint.autocomplete='off';
  endpoint.spellcheck=false;
  name.htmlFor=endpoint.id;
  const save=element('button','Simpan');
  save.onclick=()=>run({action:'set_proxy',slot:i,address:endpoint.value.trim()},'Koneksi akun '+i+' disimpan.');
  row.append(name,endpoint,save);
  $('proxyRows').append(row);
}
$('scanNetwork').onclick=async ()=>{
  try{
    const data=await invoke({action:'network'});
    $('interfaces').textContent=data.interfaces.length?data.interfaces.join(' · '):'Tidak ada adaptor VPN yang dikenali.';
  }catch{notice('Tidak dapat membaca adaptor Windows.',true);}
};
$('start').onclick=()=>run({action:'run',plan:plan()},'Pekerjaan dimulai.');
$('savePreset').onclick=()=>run({action:'add_preset',text:$('preset').value},'Preset disimpan.');
$('applyPreset').onclick=()=>{ $('preset').value=current.presets[$('presets').selectedIndex];dirty=true; };
$('dropPreset').onclick=()=>run({action:'drop_preset',index:$('presets').selectedIndex},'Preset dihapus.');
$('stop').onclick=()=>run({action:'stop'},'Diskusi dihentikan dan jadwal dijeda.');
$('connect').onclick=()=>run({action:'connect',bot:{token:$('token').value.trim(),owner:Number($('owner').value)}},'Menghubungkan bot pribadi.');
$('disconnect').onclick=()=>run({action:'disconnect'},'Bot diputuskan.');
$('saveSpace').onclick=()=>run({action:'save_space',url:$('spaceUrl').value.trim()},'Tautan tersimpan.');
$('backup').onclick=()=>run({action:'backup'},'Cadangan lokal dibuat.');
$('restore').onclick=()=>run({action:'restore'},'Cadangan dipulihkan dalam mode simulasi.');
for(const slot of slots){
  const row=element('div','','usageRow');
  const desc=element('div');
  const title=element('strong');
  title.id='account'+slot;
  const stamp=element('small');
  stamp.id='stamp'+slot;
  desc.append(title,stamp);
  const value=element('input');
  value.id='usage'+slot;
  value.type='number';
  value.min=0;
  value.max=100;
  value.setAttribute('aria-label','Pemakaian akun '+slot+' dalam persen');
  const read=element('button','Baca');
  read.id='probe'+slot;
  read.onclick=()=>run({action:'probe',slot},'Persentase terbaca dari panel.');
  const save=element('button','Simpan');
  save.onclick=()=>run({action:'usage',slot,value:value.value===''?null:Number(value.value)},'Data pemakaian disimpan.');
  row.append(desc,value,element('span','%'),save,read);
  $('usageRows').append(row);
}
function renderMonitor(data,old){
  for(const i of slots){
    const name=data.names[i-1]||'Akun '+i;
    $('account'+i).textContent=name+(data.opened.includes(i)?' · Terbuka':' · Tertutup');
    $('stamp'+i).textContent=data.updated[i-1]||'Belum ada data';
    $('probe'+i).disabled=!data.opened.includes(i);
    if(!old || data.usage[i-1]!==old.usage[i-1] || data.updated[i-1]!==old.updated[i-1]) $('usage'+i).value=data.usage[i-1]??'';
  }
  if(old && JSON.stringify(old.history)===JSON.stringify(data.history) && JSON.stringify(old.names)===JSON.stringify(data.names))return;
  const replies=data.history.flatMap(r=>r.replies.map(x=>({slot:x.slot,live:r.live})));
  $('stats').replaceChildren(...slots.map(i=>{
    const rows=replies.filter(x=>x.slot===i);
    const live=rows.filter(x=>x.live).length;
    return element('p',(data.names[i-1]||'Akun '+i)+' · '+live+' Muse · '+(rows.length-live)+' simulasi');
  }));
}
run({action:'status'});
setInterval(()=>run({action:'status'}),1000);

'use strict';
const pick = (label,value) => Object.assign(element('option',label),{value});
const button = (text,handler) => Object.assign(element('button',text),{onclick:handler});
const stageNames = {todo:'Belum mulai',doing:'Dikerjakan',done:'Selesai',draft:'Draf',review:'Tinjauan',approved:'Disetujui',published:'Terbit',open:'Terbuka',closed:'Ditutup'};
const slotName = i => current.names[i-1] || 'Akun '+i;
const seat = i => pick(slotName(i),i);
function updateEditor(){
  const kind=$('itemKind').value;
  $('itemLabel').textContent=kind==='chat'?'Pesan':kind==='poll'?'Pertanyaan':'Judul';
  $('itemTitle').maxLength=kind==='chat'?2000:140;
  $('itemExtra').hidden=kind==='chat';
  $('itemTextLabel').textContent=kind==='poll'?'Pilihan, satu per baris':kind==='skill'?'Instruksi':'Catatan';
  $('priority').hidden=kind!=='task';
  $('skillFile').hidden=kind!=='skill';
  $('prepareTalk').hidden=kind!=='chat' && kind!=='task';
  $('assignee').hidden=kind==='poll' || kind==='skill';
}
$('itemKind').onchange=()=>{updateEditor();drawBoard();};
$('hqRoom').onchange=drawBoard;
$('deputy').onchange=()=>run({action:'deputy',slot:Number($('deputy').value)||null},'Wakil diperbarui.');
$('newRoom').onclick=async ()=>{
  const name=window.prompt('Nama ruang baru');
  if(!name?.trim())return;
  await run({action:'room',name:name.trim()},'Ruang dibuat.');
  if(current.board.rooms.includes(name.trim())){$('hqRoom').value=name.trim();drawBoard();}
};
$('renameRoom').onclick=async()=>{
  const room=$('hqRoom').value;
  const name=window.prompt('Nama baru ruang',room)?.trim();
  if(!name||name===room)return;
  await run({action:'edit_room',room,name},'Ruang diganti nama.');
  if(!current.board.rooms.includes(room)&&current.board.rooms.includes(name)){
    if(activeRoom===room)activeRoom=name;
    $('hqRoom').value=name;
    drawBoard();
    preview();
  }
};
$('removeRoom').onclick=async()=>{
  const room=$('hqRoom').value;
  if(!window.confirm('Hapus ruang kosong '+room+'?'))return;
  await run({action:'edit_room',room,name:null},'Ruang dihapus.');
  if(!current.board.rooms.includes(room)&&activeRoom===room){activeRoom=null;preview();}
};
$('skillFile').onchange=async ()=>{
  const file=$('skillFile').files[0];
  if(!file)return;
  if(!/\.(txt|md)$/i.test(file.name)||file.size>16000){notice('Pilih berkas TXT atau MD kecil.',true);return;}
  const text=await file.text();
  if(text.length>4000 || text.includes('\0')){notice('Skill maksimal 4.000 karakter teks.',true);return;}
  $('itemTitle').value=file.name.replace(/\.[^.]+$/,'').slice(0,140);
  $('itemText').value=text;
};
$('addItem').onclick=async ()=>{
  const kind=$('itemKind').value;
  const text=$('itemText').value.trim();
  const item={kind,room:$('hqRoom').value,title:$('itemTitle').value.trim(),
    owner:$('assignee').value?slotName(Number($('assignee').value)):'Anda',
    priority:kind==='task'?$('priority').value:'normal',
    text:kind==='poll'||kind==='chat'?'':text,
    options:kind==='poll'?text.split('\n').map(s=>s.trim()).filter(Boolean):[]};
  const size=current.board.items.length;
  await run({action:'add_item',item},'Entri tersimpan.');
  if(current.board.items.length>size){$('itemTitle').value='';$('itemText').value='';$('skillFile').value='';}
};
function prepareTalk(topic){
  if(!topic.trim()){notice('Isi topik terlebih dahulu.',true);return;}
  const context=current.board.items.filter(i=>i.kind==='chat' && i.room===$('hqRoom').value && !i.owner.startsWith('Simulasi ·')).slice(0,5).reverse().map(i=>i.owner+': '+i.title).join('\n');
  $('topic').value=topic.slice(0,2000);
  activeRoom=$('hqRoom').value;
  $('preset').value=context.slice(-1200);
  $('workflow').value='relay';
  $('mode').value='demo';
  $('daily').checked=false;
  if(current.board.deputy) {
    for(const i of slots) $('slot'+i).checked=current.connected.includes(i);
    preview();
    $('moderator').value=current.board.deputy;
  }
  dirty=true;
  preview();
  chooseView('room');
  notice('Periksa topik dan konteks sebelum memulai. Mode simulasi dipilih.');
}
$('prepareTalk').onclick=()=>prepareTalk($('itemTitle').value);
$('detach').onclick=()=>{activeRoom=null;dirty=true;preview();};
$('boardSearch').oninput=drawBoard;
function prepareAccount(item,slot){
  for(const i of slots)$('slot'+i).checked=i===slot;
  $('workflow').value='broadcast';
  $('daily').checked=false;
  $('mode').value='demo';
  $('preset').value='';
  $('topic').value=(item.title+'\n'+item.text).trim().slice(0,2000);
  activeRoom=item.room;
  dirty=true;
  preview();
  chooseView('room');
  notice('Periksa teks sebelum mengirim. Mode simulasi dipilih.'+(item.title.length+item.text.length>1999?' Teks dibatasi 2.000 karakter.':''));
}
function drawBoard(){
  const room=$('hqRoom').value;
  $('renameRoom').disabled=room==='general'||current.running;
  $('removeRoom').disabled=$('renameRoom').disabled||current.board.items.some(i=>i.room===room);
  const kind=$('itemKind').value;
  const term=$('boardSearch').value.trim().toLowerCase();
  const items=current.board.items.filter(i=>i.room===room && i.kind===kind &&
    [i.title,i.owner,i.text,...i.options].some(value=>value.toLowerCase().includes(term)));
  const list=$('board');
  list.replaceChildren();
  if(!items.length)list.append(element('p',term?'Tidak ada hasil pencarian.':'Belum ada entri di ruang ini.'));
  for(const item of items){
    const row=element('article','','hqItem');
    row.append(element('small',item.created+' · '+item.owner+(kind==='task'?' · '+item.priority:'')));
    row.append(element('strong',item.title));
    if(item.text)row.append(element('p',item.text));
    const actions=element('div','','actions');
    if(kind==='task'||kind==='stock'){
      const choices=kind==='task'?['todo','doing','done']:['draft','review','approved','published'];
      const select=element('select');
      select.setAttribute('aria-label','Status '+item.title);
      select.append(...choices.map(v=>pick(stageNames[v],v)));
      select.value=item.status;
      select.onchange=()=>run({action:'change_item',id:item.id,status:select.value},'Status diperbarui.');
      actions.append(select);
    }
    if(kind==='poll'){
      const voters=element('select');
      voters.setAttribute('aria-label','Catat suara akun');
      voters.append(...slots.map(seat));
      for(const [i,option] of item.options.entries()){
        const count=item.votes.filter(v=>v===i).length;
        const vote=button(option+' · '+count,()=>run({action:'vote',id:item.id,slot:Number(voters.value),choice:i},'Suara dicatat.'));
        vote.disabled=item.status==='closed';
        actions.append(vote);
      }
      if(item.status==='open'){
        actions.prepend(voters);
        actions.append(button('Tutup',()=>run({action:'change_item',id:item.id,status:'closed'},'Jajak pendapat ditutup.')));
      }else actions.append(element('small','Ditutup'));
    }
    if(kind==='task'||kind==='chat')actions.append(button('Diskusikan',()=>prepareTalk(item.title)));
    if(['task','skill','chat'].includes(kind)&&current.connected.length){
      const target=element('select');
      target.setAttribute('aria-label','Akun tujuan untuk '+item.title);
      target.append(...current.connected.map(seat));
      actions.append(target,button('Siapkan untuk akun',()=>prepareAccount(item,Number(target.value))));
    }
    if(kind==='skill')actions.append(button('Pakai sebagai preset',()=>{
      $('preset').value=item.text.slice(0,1200);
      $('templates').open=true;
      dirty=true;
      chooseView('room');
      if(item.text.length>1200)notice('Preset hanya memuat 1.200 karakter pertama.');
    }));
    actions.append(button('Hapus',()=>{
      if(window.confirm('Hapus entri ini dari ruang kerja?'))run({action:'delete_item',id:item.id},'Entri dihapus.');
    }));
    row.append(actions);
    list.append(row);
  }
}
function office(data) {
  const c=$('office').getContext('2d');
  c.clearRect(0,0,640,300);
  const project=(x,y,z=0)=>[320+62*(x-y),152+26*(x+y)-z];
  function face(points,color){
    c.fillStyle=color;
    c.beginPath();points.forEach(p=>c.lineTo(...project(...p)));c.closePath();c.fill();
  }
  function block(x,y,w,d,z,h,top,side){
    face([[x,y+d,z],[x+w,y+d,z],[x+w,y+d,z+h],[x,y+d,z+h]],side);
    face([[x+w,y,z],[x+w,y+d,z],[x+w,y+d,z+h],[x+w,y,z+h]],'#273e4e');
    face([[x,y,z+h],[x+w,y,z+h],[x+w,y+d,z+h],[x,y+d,z+h]],top);
  }
  block(-2.4,-2.4,4.8,4.8,-9,9,'#263340','#1e2733');
  const desks=[[-1.75,-1.75],[.65,-1.75],[-1.75,.65],[.65,.65],[-.55,-.55]];
  const sorted=desks.map(([x,y],index)=>({x,y,index})).sort((a,b)=>a.x+a.y-b.x-b.y);
  for(const {x,y,index} of sorted){
    const i=index+1;
    const active=data.connected.includes(i);
    block(x,y,1.08,.78,0,14,'#607789','#344756');
    block(x+.15,y+.08,.78,.1,14,30,active?'#8cded2':'#718399','#344f62');
    block(x+.25,y+.44,.6,.22,14,3,'#b1bfca','#51626a');
    const [cx,cy]=project(x+.5,y+.95,25);
    c.fillStyle=data.board.deputy===i?'#f1bf70':active?'#8cded2':'#aec2d3';
    c.beginPath();c.arc(cx,cy,12,0,Math.PI*2);c.fill();
    c.fillStyle='#142231';c.font='bold 14px Segoe UI';c.textAlign='center';c.fillText(i,cx,cy+5);
  }
}
let hideTimer;
function hideKey(){clearTimeout(hideTimer);$('hubKey').value='';$('hubKey').type='password';}
$('rotateKey').onclick=()=>{
  if(!window.confirm('Ganti token? Klien perlu memakai token baru.'))return;
  hideKey();
  run({action:'rotate_key'},'Token baru siap ditampilkan.');
};
$('clearActivity').onclick=()=>run({action:'clear_activity'},'Aktivitas dibersihkan.');
$('startHub').onclick=()=>run({action:'start_hub',write:$('allowWrite').checked,send:$('allowSend').checked},'MCP aktif di komputer ini.');
$('stopHub').onclick=()=>{hideKey();run({action:'stop_hub'},'MCP dihentikan.');};
$('revealKey').onclick=async ()=>{
  try{
    const result=await invoke({action:'show_key'});
    $('hubKey').value=result.token;
    $('hubKey').type='text';
    clearTimeout(hideTimer);
    hideTimer=setTimeout(hideKey,30000);
  }catch{notice('MCP Hub belum aktif.',true);}
};
document.addEventListener('visibilitychange',()=>{if(document.hidden)hideKey();});
document.querySelectorAll('nav button').forEach(b=>b.addEventListener('click',hideKey));
for(const id of ['accept','reject'])$(id).onclick=()=>run({action:'decide',id:current.hub.pending.id,accept:id==='accept'});
const liveSlots=new Set();
function renderHQ(data,previous){
  for(const i of slots){
    if(!data.connected.includes(i))liveSlots.delete(i);
    else if(!previous?.connected.includes(i))liveSlots.add(i);
  }
  const ready=slots.filter(i=>liveSlots.has(i));
  $('liveHint').textContent=ready.length<2?'Pilih minimal dua akun yang sudah diperiksa.':'Tujuan: '+ready.map(slotName).join(', ')+'. Jawaban diteruskan ke akun berikutnya.';
  $('liveStart').disabled=ready.length<2||data.running;
  $('liveStop').hidden=!data.running;
  const last=data.history[0];
  $('liveStatus').textContent=last?.live?last.outcome+' · '+last.replies.length+' balasan':'';
  const hub=data.hub;
  $('activity').replaceChildren(...(hub?.activity||[]).map(row=>element('li',row)));
  $('clearActivity').disabled=!hub?.activity.length;
  $('rotateKey').disabled=!!(hub?.pending||hub?.running);
  if(previous?.running!==data.running)drawBoard();
  $('startHub').hidden=!!hub;
  $('stopHub').hidden=$('hubDetails').hidden=!hub;
  $('allowWrite').disabled=$('allowSend').disabled=!!hub;
  if(hub){
    $('allowWrite').checked=hub.write;
    $('allowSend').checked=hub.send;
    $('endpoint').value=hub.endpoint;
  }else if(previous?.hub)hideKey();
  $('approval').hidden=!hub?.pending;
  if(hub?.pending){
    const p=hub.pending;
    $('approvalText').textContent='Akun '+p.slots.join(' → ')+'\n'+p.topic+(p.next?'\nInstruksi berikutnya: '+p.next:'');
  }
  const same=key=>previous && JSON.stringify(previous[key])===JSON.stringify(data[key]);
  if(!same('names')){
    for(const id of ['assignee','deputy']){
      const select=$(id);
      select.replaceChildren(pick(id==='deputy'?'Tanpa wakil':'Anda',''),...slots.map(seat));
    }
  }
  if(!same('board')||!same('names')){
    const room=$('hqRoom').value;
    $('hqRoom').replaceChildren(...data.board.rooms.map(n=>pick(n,n)));
    $('hqRoom').value=data.board.rooms.includes(room)?room:'general';
    $('deputy').value=data.board.deputy||'';
    drawBoard();
  }
  if(!same('connected')||!same('opened')||!same('board')||!same('names')){
    if(!same('connected'))drawBoard();
    office(data);
    $('team').replaceChildren(...slots.map(i=>{
      const row=element('div','','line');
      const select=element('input');
      select.type='checkbox';
      select.checked=liveSlots.has(i);
      select.disabled=!data.connected.includes(i)||data.running;
      select.onchange=()=>{
        if(select.checked)liveSlots.add(i);else liveSlots.delete(i);
        renderHQ(current,current);
      };
      const label=element('label');
      label.append(select,element('span',i+' · '+slotName(i)));
      row.append(label,element('small',data.connected.includes(i)?'Siap':data.opened.includes(i)?'Perlu diperiksa':'Tertutup'),button('Buka',()=>showProfile(i)));
      return row;
    }));
  }
}
updateEditor();
$('liveStart').onclick=async ()=>{
  const selected=slots.filter(i=>liveSlots.has(i));
  const deputy=current.board.deputy;
  if(selected.includes(deputy))selected.push(selected.splice(selected.indexOf(deputy),1)[0]);
  const topic=$('liveTopic').value.trim();
  if(!topic){notice('Isi topik diskusi.',true);return;}
  const request={action:'run',plan:{topic,slots:selected,workflow:'relay',time:'08:00',daily:false,live:true,debate:false,hq_room:$('hqRoom').value}};
  if(await run(request,'Diskusi dimulai.')){$('itemKind').value='chat';updateEditor();drawBoard();}
};
$('liveStop').onclick=()=>run({action:'stop'},'Diskusi dihentikan dan jadwal dijeda.');

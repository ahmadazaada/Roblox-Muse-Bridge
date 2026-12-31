'use strict';
let topics=[];
function drawTrends(){
  const keyword=$('trendFilter').value.trim().toLowerCase();
  const matches=topics.filter(t=>t.toLowerCase().includes(keyword));
  $('trends').replaceChildren(...matches.map(topic=>{
    const row=element('div','','line');
    row.append(element('span',topic),button('Jadikan topik',()=>{
      $('topic').value='Bahas topik ini dan berikan ide konten. Periksa sumber sebelum menyatakan fakta. Topik: '+topic;
      $('workflow').value='discussion';
      $('mode').value='demo';
      $('daily').checked=false;
      activeRoom=null;
      dirty=true;
      preview();
      chooseView('room');
    }));
    return row;
  }));
  if(topics.length && !matches.length) $('trends').append(element('p','Tidak ada topik yang cocok.'));
}
$('trendFilter').oninput=drawTrends;
$('fetchTrends').onclick=async ()=>{
  $('fetchTrends').disabled=true;
  try{
    topics=(await invoke({action:'trends'})).topics;
    drawTrends();
  }catch{notice('Google Trends tidak tersedia. Coba lagi nanti.',true);}
  finally{$('fetchTrends').disabled=false;}
};
$('draftPrompt').onclick=()=>{
  const title=$('socialTitle').value.trim();
  if(!title){notice('Isi judul konten terlebih dahulu.',true);return;}
  $('topic').value='Tulis caption sosial singkat dan tiga tagar untuk: '+title;
  $('workflow').value='broadcast';
  $('mode').value='demo';
  $('daily').checked=false;
  activeRoom=null;
  slots.forEach(i=>$('slot'+i).checked=i===1);
  dirty=true;
  preview();
  chooseView('room');
};
$('useReply').onclick=()=>{
  const last=current.history.find(r=>r.live && r.replies.length);
  if(!last){notice('Belum ada jawaban dari Muse.',true);return;}
  $('caption').value=last.replies.at(-1).text;
};
$('saveSocial').onclick=async ()=>{
  const item={kind:'stock',room:$('hqRoom').value,title:$('socialTitle').value.trim(),text:$('caption').value.trim(),owner:'Anda'};
  if(await run({action:'add_item',item},'Draf tersimpan di HQ.')){
    $('itemKind').value='stock';
    updateEditor();
    drawBoard();
    chooseView('hq');
  }
};

let clips=[],job=null;
const video=$('preview');
const status=text=>$('videoStatus').textContent=text;
function loadClip(clip){
  video.hidden=false;
  video.src=clip.url;
  video.load();
}
$('clips').onchange=()=>{
  if(job)return;
  video.pause();
  video.removeAttribute('src');
  video.load();
  clips.forEach(c=>URL.revokeObjectURL(c.url));
  clips=[];
  $('clipList').replaceChildren();
  const files=[...$('clips').files];
  if(files.length>10 || files.some(f=>!f.type.startsWith('video/'))){status('Pilih hingga 10 file video.');return;}
  for(const file of files){
    const clip={url:URL.createObjectURL(file)};
    const row=element('div','','clipRow');
    const input=(label,value)=>{
      const el=element('input');
      el.type='number';el.min=0;el.step='0.1';el.value=value;
      el.setAttribute('aria-label',label+' '+file.name);
      return el;
    };
    clip.start=input('Mulai dalam detik',0);
    clip.end=input('Akhir dalam detik','');
    clip.end.placeholder='Akhir';
    row.append(button(file.name,()=>loadClip(clip)),clip.start,element('span','–'),clip.end,element('span','dtk'));
    $('clipList').append(row);
    clips.push(clip);
  }
  if(clips.length)loadClip(clips[0]);
  status('Atur detik awal dan akhir tiap klip. Kosongkan akhir untuk memakai sisa video.');
};
function eventOf(node,event,signal){
  return new Promise((resolve,reject)=>{
    const local=new AbortController();
    const finish=fn=>()=>{local.abort();signal.removeEventListener('abort',onAbort);fn();};
    const onAbort=finish(reject);
    if(signal.aborted){reject();return;}
    signal.addEventListener('abort',onAbort,{once:true});
    node.addEventListener(event,finish(resolve),{once:true,signal:local.signal});
    node.addEventListener('error',finish(reject),{once:true,signal:local.signal});
  });
}
async function exportClips(signal){
  const type=['video/webm;codecs=vp9,opus','video/webm;codecs=vp8,opus','video/webm'].find(s=>MediaRecorder.isTypeSupported(s));
  if(!type)throw new Error('Format WebM tidak tersedia di WebView2 ini.');
  const canvas=document.createElement('canvas');
  const ctx=canvas.getContext('2d');
  const player=document.createElement('video');
  player.playsInline=true;
  const audio=new AudioContext();
  const node=audio.createMediaElementSource(player);
  const output=audio.createMediaStreamDestination();
  node.connect(output);
  await audio.resume();
  let recorder,stream,frame;
  const parts=[];
  let total=0;
  try{
    for(const [index,clip] of clips.entries()){
      const metadata=eventOf(player,'loadedmetadata',signal);
      player.src=clip.url;
      await metadata;
      const start=Number(clip.start.value);
      const end=clip.end.value===''?player.duration:Number(clip.end.value);
      if(!Number.isFinite(end)||start<0||end<=start||end>player.duration+0.05)throw new Error('Periksa rentang klip '+(index+1)+'.');
      total+=end-start;
      if(total>300)throw new Error('Total video maksimal lima menit.');
      if(start>0){
        const ready=eventOf(player,'seeked',signal);
        player.currentTime=start;
        await ready;
      }
      if(!recorder){
        const sizes={'16:9':[1280,720],'9:16':[720,1280],'1:1':[900,900]};
        const scale=Math.min(1,1280/Math.max(player.videoWidth,player.videoHeight));
        const size=sizes[$('ratio').value]||[player.videoWidth*scale,player.videoHeight*scale];
        canvas.width=Math.max(2,Math.round(size[0]/2)*2);
        canvas.height=Math.max(2,Math.round(size[1]/2)*2);
        stream=canvas.captureStream(30);
        if(!$('mute').checked)stream.addTrack(output.stream.getAudioTracks()[0]);
        recorder=new MediaRecorder(stream,{mimeType:type,videoBitsPerSecond:3500000});
        recorder.ondataavailable=e=>{if(e.data.size)parts.push(e.data);};
        recorder.start(1000);
      }else recorder.resume();
      const factor=Math.min(canvas.width/player.videoWidth,canvas.height/player.videoHeight);
      const w=player.videoWidth*factor,h=player.videoHeight*factor;
      status('Klip '+(index+1)+' dari '+clips.length+' sedang diproses.');
      await player.play();
      await new Promise((resolve,reject)=>{
        const abort=()=>{clearTimeout(frame);reject();};
        signal.addEventListener('abort',abort,{once:true});
        function draw(){
          if(player.ended||player.currentTime>=end){signal.removeEventListener('abort',abort);resolve();return;}
          ctx.fillStyle='#000';
          ctx.fillRect(0,0,canvas.width,canvas.height);
          ctx.drawImage(player,(canvas.width-w)/2,(canvas.height-h)/2,w,h);
          frame=setTimeout(draw,33);
        }
        draw();
      });
      player.pause();
      recorder.pause();
    }
    const done=eventOf(recorder,'stop',signal);
    recorder.stop();
    await done;
    if(!parts.length)throw new Error('Tidak ada data video yang dihasilkan.');
    return new Blob(parts,{type:'video/webm'});
  }finally{
    clearTimeout(frame);
    player.pause();
    player.removeAttribute('src');
    player.load();
    if(recorder && recorder.state!=='inactive')recorder.stop();
    stream?.getTracks().forEach(t=>t.stop());
    await audio.close();
  }
}
$('renderVideo').onclick=async ()=>{
  if(job||!clips.length){status('Pilih file video terlebih dahulu.');return;}
  video.pause();
  job=new AbortController();
  const deadline=setTimeout(()=>job?.abort(),330000);
  $('renderVideo').disabled=$('clips').disabled=true;
  $('cancelVideo').hidden=false;
  const save=$('saveVideo');
  if(save.href)URL.revokeObjectURL(save.href);
  save.hidden=true;
  try{
    const blob=await exportClips(job.signal);
    save.href=URL.createObjectURL(blob);
    save.hidden=false;
    status('Video siap disimpan.');
  }catch(error){
    status(job.signal.aborted?'Ekspor dihentikan.':error?.message||'Video tidak dapat diproses.');
  }finally{
    clearTimeout(deadline);
    job=null;
    $('cancelVideo').hidden=true;
    $('renderVideo').disabled=$('clips').disabled=false;
  }
};
$('cancelVideo').onclick=()=>job?.abort();

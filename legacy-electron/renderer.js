'use strict';
const $=id=>document.getElementById(id),b=window.bridge;
const labels={idle:'Belum terhubung',starting:'Menghubungkan',connected:'Terhubung',reconnecting:'Menghubungkan ulang',stopping:'Menghentikan',error:'Gagal'};
let latest, busy=false;
function render(s){
 latest=s;
 $('phase').textContent=labels[s.phase]||s.phase;
 $('phase').className=s.phase==='connected'?'good':s.phase==='error'?'warning':'';
 $('local').textContent=s.local?'Terverifikasi':'—';
 $('public').textContent=s.phase==='connected'?'Terverifikasi':'—';
 $('message').textContent=s.message;
 $('url').value=s.url||'';
 $('changed').hidden=!s.changed;
 const idle=['idle','error'].includes(s.phase);
 for(const id of ['connect','browseMcp','browseCloud','newToken'])$(id).disabled=!idle||busy;
 $('stop').disabled=idle||s.phase==='stopping';
 $('copyUrl').disabled=$('copyToken').disabled=s.phase!=='connected';
}
function logs(lines){$('logs').textContent=lines.join('\n')||'Belum ada aktivitas.';$('logs').scrollTop=$('logs').scrollHeight;}
async function invoke(fn,success,lock=false){
 if(lock){if(busy)return;busy=true;if(latest)render(latest);}
 try{const r=await fn();if(!r.ok)throw Error(r.error);if(success)success(r.value);}
 catch(e){$('feedback').textContent=e.message;}
 finally{if(lock){busy=false;if(latest)render(latest);}}
}
b.onState(render);b.onLogs(logs);
$('connect').onclick=()=>invoke(b.connect,null,true);
$('stop').onclick=()=>invoke(b.stop);
$('browseMcp').onclick=()=>invoke(b.browseMcp,p=>{if(p)$('mcpPath').value=p;},true);
$('browseCloud').onclick=()=>invoke(b.browseCloud,p=>{if(p)$('cloudPath').value=p;},true);
$('newToken').onclick=()=>{if(confirm('Ganti token lama? Muse Connector harus diperbarui.'))invoke(b.rotate,()=>$('feedback').textContent='Token baru dibuat.',true);};
$('copyToken').onclick=()=>invoke(b.copyToken,()=>$('feedback').textContent='Token disalin. Tempel ke Muse.');
$('copyUrl').onclick=()=>invoke(b.copyUrl,()=>$('feedback').textContent='URL disalin.');
$('diagnostics').onclick=()=>invoke(b.copyDiagnostics,()=>$('feedback').textContent='Diagnostik disalin.');
invoke(b.snapshot,d=>{$('mcpPath').value=d.paths.mcp||'';$('cloudPath').value=d.paths.cloud||'';render(d.state);logs(d.logs);});

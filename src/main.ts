import { translations } from './locale.js';

type Language = keyof typeof translations;
type Label = keyof typeof translations.id;
type Phase = 'idle' | 'starting' | 'ready' | 'stopping' | 'failed';
type Connection = { endpoint: string; discovered: number };
declare global {
  interface Window {
    __TAURI__?: {
      core: { invoke: <T>(name: string, args?: Record<string, boolean | string | null>) => Promise<T> };
      event: { listen: (name: string, cb: (event: { payload: unknown }) => void) => Promise<unknown> };
    };
  }
}

const element = (id: string) => document.getElementById(id)!;
const action = element('action') as HTMLButtonElement;
const copy = element('copy') as HTMLButtonElement;
const address = element('copy-address') as HTMLButtonElement;
const autoRestore = element('auto-restore') as HTMLInputElement;
const local = element('local') as HTMLInputElement;
const theme = element('theme') as HTMLSelectElement;
const endpoint = element('endpoint') as HTMLInputElement;
const labels = ['details','tools','allowed','tunnel','error','local-label','theme-label','system','dark','light','copy-address'] as const;
let lang: Language = localStorage.getItem('language') === 'en' ? 'en' : 'id';
let phase: Phase = 'idle';
let message: Label = 'intro';
let connection: Connection | undefined;
let healthy = true;
let statusTimer: ReturnType<typeof setInterval> | undefined;
let statusPending = false;
let publicClientSeen = false;
let code = '';
let publicHttpStatus: number | null = null;
let generation = 0;
let copyQueue = Promise.resolve();
let startedAt = 0;
let studioVerified = false;
const route = element('route');
const preferences = element('preferences') as HTMLDetailsElement;
element('settings').onclick = () => {
  preferences.open = true;
  element('details').focus();
  preferences.scrollIntoView({block:'start'});
};
let elapsedTimer: ReturnType<typeof setInterval> | undefined;

function render() {
  const t = translations[lang];
  if (phase==='ready' && statusTimer===undefined) {
    statusTimer=setInterval(checkConnectionStatus, 2000);
  } else if (phase!=='ready' && statusTimer!==undefined) {
    clearInterval(statusTimer);
    statusTimer=undefined;
  }
  document.documentElement.lang = lang;
  for (const key of labels) element(key).textContent = t[key];
  const en=lang==='en';
  element('new-studio').textContent = en ? 'Open new Studio' : 'Buka Studio baru';
  element('studio-guide').textContent = en ? 'Keep your current place open. Select the new instance in Muse.' : 'Biarkan place utama terbuka. Pilih instance baru di Muse.';
  element('settings').textContent = en ? 'Settings' : 'Pengaturan';
  element('reconnect').textContent = t.reconnect;
  element('reconnect-note').textContent = t['reconnect-note'];
  route.hidden = local.checked;
  route.setAttribute('aria-label', en ? 'Connection route' : 'Jalur koneksi');
  const verified = phase === 'ready' && healthy;
  action.dataset.ready = String(verified);
  const studioReady = phase === 'ready' || (phase === 'starting' && studioVerified);
  route.dataset.stage = verified ? (publicClientSeen ? 'client' : 'tunnel') : studioReady ? 'studio' : phase === 'starting' ? 'connecting' : 'idle';
  element('studio-state').textContent = studioReady ? t.active : phase === 'starting' ? t.pending : t.off;
  element('tunnel-state').textContent = verified ? t.active : studioReady ? t.pending : t.off;
  element('muse-state').textContent = verified && publicClientSeen ? t.clientDetected : verified ? (en ? 'Waiting for MCP' : 'Menunggu MCP') : t.off;
  element('mode').textContent = local.checked ? t.localMode : t.mode;
  element('allowed-value').textContent=(connection?String(connection.discovered):(en?'All discovered tools':'Semua tool ditemukan'));
  element('endpoint-label').textContent = local.checked ? t['endpoint-label'] : t.publicAddress;
  element('off').textContent = local.checked ? t.off : connection && healthy ? t.active : phase === 'starting' || connection ? t.pending : t.off;
  element('restore-label').textContent = en ? 'Show minimized Studio for screen captures' : 'Tampilkan Studio yang diminimalkan saat mengambil gambar';
  autoRestore.title = en ? 'Studio will minimize again after capture.' : 'Studio akan diminimalkan kembali setelah tangkapan selesai.';
  local.disabled = phase === 'starting' || phase === 'stopping' || !!connection;
  autoRestore.disabled = local.disabled;
  element('language').textContent = lang === 'id' ? 'EN' : 'ID';
  element('language').setAttribute('aria-label', lang === 'id' ? 'Change language to English' : 'Ubah bahasa ke Indonesia');
  element('status').textContent = phase==='ready' && !healthy ? t.recovering : t[phase];
  element('status').dataset.phase = phase==='ready' && !healthy ? 'starting' : phase;
  element('message').textContent = t[message];
  element('elapsed').hidden = phase !== 'starting';
  element('elapsed').textContent = phase === 'starting' ? Math.floor((Date.now()-startedAt)/1000)+' s' : '';
  if(phase === 'starting' && elapsedTimer === undefined){
    elapsedTimer=setInterval(()=>{element('elapsed').textContent=Math.floor((Date.now()-startedAt)/1000)+' s';},1000);
  } else if(phase !== 'starting' && elapsedTimer !== undefined){
    clearInterval(elapsedTimer);
    elapsedTimer=undefined;
  }
  action.textContent = phase === 'starting' ? t.cancel : phase === 'ready' ? t.disconnect : t.connect;
  authControls.disabled = phase === "starting" || phase === "stopping" || !!connection;
  if (authControls.disabled) hideSecret();
  updateAuth();
  action.disabled = authBusy || (mode.value==="saved" && !saved) || phase === 'stopping' || message === 'cleanup';
  const available = !!reconnectText();
  (element('reconnect') as HTMLButtonElement).disabled = !available;
  if (!available) element('reconnect-status').textContent = '';
  endpoint.value = connection?.endpoint ?? '';
  endpoint.disabled = !connection;
  copy.disabled = !connection || !healthy;
  address.disabled = copy.disabled;
  copy.textContent = t.copy;
  element('hint').textContent = mode.value==='saved' ? (lang==='en'?'Persistent token · clipboard history may retain copies.':'Token persisten · riwayat clipboard dapat menyimpan salinan.') : t.hint;
  element('count').textContent = connection ? String(connection.discovered) : '—';
  element('code').textContent = code || (publicHttpStatus ? 'MCP HTTP '+publicHttpStatus : '—');
}

function fail(reason: unknown, lost = false) {
  generation++;
  connection = undefined;
  publicHttpStatus = null;
  publicClientSeen = false;
  healthy = true;
  phase = 'failed';
  code = typeof reason === 'string' && /^(?:[a-z_]{1,40}|http_[1-5][0-9]{2})$/.test(reason) ? reason : 'network';
  message = code === 'cleanup_failed' ? 'cleanup' : lost ? (local.checked ? 'lost' : 'publicLost') :
    code === 'process_query' ? 'missing' : code === 'dependency_failed' ? 'dependencyError' :
    code === 'auth_bypass' ? 'authError' : code === 'dns_not_found' || code === 'dns_temporary' ? 'dnsError' : local.checked ? 'retry' : 'network';
  render();
}

function reasonCode(payload: unknown) {
  return typeof payload==='object' && payload && 'http' in payload ? 'http_'+String(payload.http) : payload;
}

async function checkConnectionStatus() {
  if (phase!=='ready' || statusPending || !window.__TAURI__) return;
  const current=generation;
  statusPending=true;
  try {
    const state=await window.__TAURI__.core.invoke<{running:boolean;healthy:boolean;client_seen:boolean;reason:unknown;public_http_status:number|null}>('connection_status');
    if(current!==generation || phase!=='ready')return;
    if(!state.running){fail(reasonCode(state.reason ?? 'process_exited'),true);return;}
    const healthCode=state.healthy ? '' : String(reasonCode(state.reason ?? 'network'));
    if(healthy!==state.healthy || publicClientSeen!==state.client_seen || code!==healthCode || publicHttpStatus!==state.public_http_status){
      publicHttpStatus=state.public_http_status;
      code=healthCode;
      const healthChanged=healthy!==state.healthy;
      healthy=state.healthy;
      publicClientSeen=state.client_seen;
      if(healthChanged)message=healthy ? 'publicReady' : 'recovering';
      render();
    }
  } catch {
    if(current===generation && phase==='ready')fail('network',true);
  } finally {statusPending=false;}
}

const savedTheme = localStorage.getItem('theme');
autoRestore.checked = localStorage.getItem('autoRestore') === 'true';
autoRestore.onchange = () => localStorage.setItem('autoRestore', String(autoRestore.checked));

if(savedTheme === 'dark' || savedTheme === 'light') theme.value = savedTheme;
document.documentElement.dataset.theme = theme.value;
theme.addEventListener('change', () => { document.documentElement.dataset.theme = theme.value; localStorage.setItem('theme',theme.value); });
local.addEventListener('change', () => {
  message = local.checked ? 'intro' : 'publicIntro';
  code = '';
  phase = 'idle';
  render();
});
element('language').addEventListener('click', () => { lang = lang === 'id' ? 'en' : 'id'; localStorage.setItem('language',lang); render(); });
action.addEventListener('click', async () => {
  if (!window.__TAURI__) { message = 'unavailable'; render(); return; }

  const stopping = phase === 'starting' || phase === 'ready';
  if(!stopping && !confirm(lang==='en'?'Full access allows anyone with the token to run Roblox tools and modify your game. Connect?':'Pemegang token dapat menjalankan semua tool Roblox dan mengubah game. Hubungkan dengan akses penuh?')) return;
  const current = ++generation;
  phase = stopping ? 'stopping' : 'starting';
  if(!stopping) {
    startedAt = Date.now();
    studioVerified = false;
  }
  message = stopping ? 'waiting' : 'checking';
  connection = undefined;
  publicHttpStatus = null;
  publicClientSeen = false;
  code = '';
  render();
  try {
    if (stopping) {
      await window.__TAURI__.core.invoke('disconnect');
      if (current !== generation) return;
      phase = 'idle';
      message = local.checked ? 'intro' : 'publicIntro';
    } else {
      const result = await window.__TAURI__.core.invoke<Connection>('connect', { public: !local.checked, persistent: mode.value === 'saved', fullAccess: true, autoRestore: autoRestore.checked });
      if (current !== generation) return;
      healthy = true;
      connection = result;
      phase = 'ready';
      message = local.checked ? 'verified' : 'publicReady';
    }
    render();
  } catch (error) {
    if (current === generation) fail(error);
  }
});

async function copyValue(token: boolean) {
  if (!connection || !healthy || !window.__TAURI__) return;
  const current = generation;
  await copyQueue;
  if (current !== generation || !connection || !healthy) return;
  try {
    await window.__TAURI__.core.invoke('copy_token', { token });
    if (current === generation) message = token ? 'copied' : 'addressCopied';
  } catch {
    if (current === generation) message = 'copyFailed';
  } finally {
    render();
  }
}
copy.addEventListener('click', () => { copyQueue = copyValue(true); });
address.addEventListener('click', () => { copyQueue = copyValue(false); });

const mode = element('persistent') as HTMLSelectElement;
const authControls = element('auth-controls') as HTMLFieldSetElement;
const secret = element('secret') as HTMLInputElement;
let saved = false;
let editing = false;
let authBusy = true;
let authError = false;
function hideSecret() {
  secret.value = '';
  secret.hidden = true;
  secret.type = 'password';
  secret.readOnly=false;
  editing = false;
}
function updateAuth() {
  const en = lang === 'en';
  const labels = en ? ['Authentication settings','Token mode','Automatic · new token each time','Manual / Persistent · reuse token','Generate','Edit','Show','Rotate','Delete'] :
    ['Pengaturan autentikasi','Mode token','Otomatis · token baru tiap koneksi','Manual / Persisten · gunakan kembali','Buat','Edit','Tampilkan','Rotasi','Hapus'];
  element('auth-title').textContent=labels[0];
  element('auth-label').textContent=labels[1];
  mode.options[0].text=labels[2];
  mode.options[1].text=labels[3];
  const manual=mode.value==='saved';
  ['generate','edit','show','rotate','delete'].forEach((id,i)=>{
    const button=element(id) as HTMLButtonElement;
    button.textContent=labels[i+4];
    button.disabled=authBusy || !manual || (editing && id!=='edit') || (id==='generate'?saved:id!=='edit'&&!saved);
  });
  if(editing) element('edit').textContent=en?'Save':'Simpan';
  if(secret.readOnly) element('show').textContent=en?'Hide':'Sembunyikan';
  element('auth-status').textContent=authError ? (en?'Check storage and use 64 random lowercase hex characters.':'Periksa penyimpanan dan gunakan 64 karakter heksadesimal acak huruf kecil.') :
    manual ? (saved ? (en?'Saved in Windows Credential Manager':'Tersimpan di Windows Credential Manager') : (en?'Generate or enter 64 random lowercase hex characters.':'Buat atau masukkan 64 karakter heksadesimal acak huruf kecil.')) : '';
  mode.disabled=authBusy;
}
async function authenticate(operation:string) {
  if(!window.__TAURI__){authBusy=false;render();return;}
  if(operation==='edit'&&!editing){
    hideSecret(); editing=true;secret.hidden=false;secret.focus();updateAuth();return;
  }
  if(operation==='show'&&!secret.hidden){hideSecret();updateAuth();return;}
  const input=operation==='edit'?secret.value:null;
  const changing=['edit','rotate','delete'].includes(operation)&&saved;
  if(changing&&!confirm(lang==='en'?'Invalidate the saved token? Update Muse afterward.':'Batalkan token tersimpan? Perbarui Muse setelahnya.'))return;
  authBusy=true;authError=false;render();
  try {
    const result=await window.__TAURI__.core.invoke<string|null>('authentication',{operation,value:input,confirmed:changing});
    hideSecret();
    if(operation==='show'){
      secret.value=result??'';secret.type='text';secret.readOnly=true;secret.hidden=false;
      setTimeout(()=>{if(secret.readOnly){hideSecret();updateAuth();}},15000);
    }else{
      saved=!!result;
      mode.value=saved && (operation!=='status'||localStorage.getItem('tokenMode')!=='auto')?'saved':'auto';
      localStorage.setItem('tokenMode',mode.value);
    }
  }catch{authError=true;hideSecret();if(operation==='status'&&localStorage.getItem('tokenMode')==='saved')mode.value='saved';}
  finally{authBusy=false;render();}
}
mode.onchange=()=>{localStorage.setItem('tokenMode',mode.value);hideSecret();render();};
element('auth').addEventListener('toggle',()=>{hideSecret();updateAuth();});
window.addEventListener('blur',()=>{hideSecret();updateAuth();});
for(const id of ['generate','edit','show','rotate','delete']) element(id).onclick=()=>authenticate(id);
message = 'publicIntro';
function reconnectText() {
  const url = connection?.endpoint;
  if (phase !== 'ready' || !healthy || local.checked || !url || !/^https:\/\/[a-z0-9-]+\.trycloudflare\.com\/mcp$/.test(url)) return '';
  return translations[lang].reconnectPrompt + '\n\n' + url;
}
element('reconnect').onclick = async () => {
  const prompt = reconnectText();
  if (!prompt) return;
  const t = translations[lang];
  const status = element('reconnect-status');
  try {
    await navigator.clipboard.writeText(prompt);
    if (prompt === reconnectText()) status.textContent = t.reconnectCopied;
  } catch {
    if (prompt === reconnectText()) status.textContent = t.reconnectFailed + ' ' + prompt;
  }
};
element('language').addEventListener('click', () => {
  element('reconnect-status').textContent = '';
});
render();
authenticate('status');
window.__TAURI__?.event.listen('gateway-progress', ({ payload }) => {
  if (phase !== 'starting') return;
  if (payload === 'dependency' || payload === 'registration' || payload === 'public_verification') {
    studioVerified = true;
    message = payload;
  }
  if (payload === 'retry') message = 'retrying';
  render();
}).catch(() => fail('network'));
window.__TAURI__?.event.listen('gateway-lost', ({ payload }) => {
  if(phase==='ready' || phase==='starting')fail(reasonCode(payload), true);
}).catch(() => fail('network'));
window.__TAURI__?.event.listen('gateway-health', ({ payload }) => {
  if (phase !== 'ready' || local.checked) return;
  healthy = payload === true;
  message = healthy ? 'publicReady' : 'recovering';
  render();
}).catch(() => fail('network'));

const newStudio = element('new-studio') as HTMLButtonElement;
newStudio.onclick = async () => {
  if (!window.__TAURI__ || newStudio.disabled) return;
  const en = lang === 'en';
  if (!confirm(en ? 'Open another Studio window? Keep your current place open.' : 'Buka jendela Studio baru? Place utama tetap terbuka.')) return;
  newStudio.disabled = true;
  const status = element('studio-launch');
  status.textContent = en ? 'Checking Studio…' : 'Memeriksa Studio…';
  try {
    await window.__TAURI__.core.invoke('open_studio_window');
    status.textContent = en ? 'Wait for the start page, then ask Muse to run list_roblox_studios and select the new studio_id.' : 'Tunggu halaman awal, lalu minta Muse menjalankan list_roblox_studios dan memilih studio_id baru.';
  } catch {
    status.textContent = en ? 'Could not verify or launch Studio. Open a second window manually.' : 'Studio gagal diverifikasi atau dibuka. Buka jendela kedua secara manual.';
  } finally {
    newStudio.disabled = false;
  }
};
'use strict';
const {app,BrowserWindow,ipcMain,dialog,clipboard,safeStorage,session}=require('electron');
const {execFile}=require('node:child_process');
const {promisify}=require('node:util');
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const {pathToFileURL}=require('node:url');
const {Controller}=require('./lib/controller');
const {LAUNCHER,gatewayArgs,childEnv,managed,portFree,redact}=require('./lib/core');
let win,controller,settings={},token='',logs=[],quitAllowed=false,quitting=false,browsing=false,clipboardTimer;
const root=()=>app.getPath('userData');
const file=()=>path.join(root(),'settings.json');
const run=()=>path.join(root(),'runtime');
const helper=()=>app.isPackaged?path.join(process.resourcesPath,'JobRunner.exe'):path.join(__dirname,'native','JobRunner.exe');
const page=pathToFileURL(path.join(__dirname,'index.html')).href;
const validFile=(p,ext)=>typeof p==='string'&&path.isAbsolute(p)&&!p.startsWith('\\\\')&&!/[\r\n"\0]/.test(p)&&ext.includes(path.extname(p).toLowerCase())&&fs.statSync(p,{throwIfNoEntry:false})?.isFile();
function send(channel,data){if(win&&!win.isDestroyed()&&!win.webContents.isDestroyed())win.webContents.send(channel,data);}
function log(message){logs.push(new Date().toISOString()+' '+redact(message,[token]).slice(0,500));logs=logs.slice(-150);send('logs',logs);}
function publish(state){if(['idle','error','stopping'].includes(state.phase))clearClipboard();send('state',state);}
function save(){
 fs.mkdirSync(root(),{recursive:true});
 const tmp=file()+'.tmp';
 fs.writeFileSync(tmp,JSON.stringify(settings,null,2),{mode:0o600});
 fs.renameSync(tmp,file());
}
function load(){
 const candidates=[app.isPackaged&&path.join(process.resourcesPath,'tools','cloudflared.exe'),process.env.PORTABLE_EXECUTABLE_DIR&&path.join(process.env.PORTABLE_EXECUTABLE_DIR,'cloudflared.exe'),'D:\\RobloxMCPBridge\\cloudflared.exe'].filter(Boolean);
 let prior={};
 if(fs.existsSync(file()))prior=JSON.parse(fs.readFileSync(file(),'utf8'));
 settings={mcpBatPath:typeof prior.mcpBatPath==='string'?prior.mcpBatPath:path.join(process.env.LOCALAPPDATA||root(),'Roblox','mcp.bat'),cloudflaredPath:typeof prior.cloudflaredPath==='string'?prior.cloudflaredPath:(candidates.find(p=>fs.existsSync(p))||candidates.at(-1)),encryptedToken:typeof prior.encryptedToken==='string'?prior.encryptedToken:undefined};
 if(Object.hasOwn(prior,'apiKey')){delete settings.encryptedToken;save();log('Token plaintext lama diganti saat Connect. Hapus salinan lama secara manual jika ada.');}
}
function secureToken(rotate=false){
 if(process.platform!=='win32'||!safeStorage.isEncryptionAvailable())throw Error('Enkripsi Windows DPAPI tidak tersedia; koneksi diblokir.');
 if(!rotate&&token)return token;
 if(!rotate&&settings.encryptedToken){
  try{const value=safeStorage.decryptString(Buffer.from(settings.encryptedToken,'base64'));if(!/^[a-f0-9]{64}$/.test(value))throw Error();token=value;return token;}
  catch{throw Error('Token terenkripsi tidak dapat dibuka. Klik Rotasi token sebelum Connect.');}
 }
 const value=crypto.randomBytes(32).toString('hex');
 const old=settings.encryptedToken;settings.encryptedToken=safeStorage.encryptString(value).toString('base64');
 try{save();}catch(e){settings.encryptedToken=old;throw Error('Gagal menyimpan token terenkripsi.');}
 token=value;return token;
}
async function studioOpen(){
 const exe=path.join(process.env.SystemRoot||'C:\\Windows','System32','tasklist.exe');
 const {stdout}=await promisify(execFile)(exe,['/FI','IMAGENAME eq RobloxStudioBeta.exe','/FO','CSV','/NH'],{windowsHide:true,timeout:5000});
 return /"RobloxStudioBeta\.exe"/i.test(stdout);
}
async function preflight(){
 if(process.platform!=='win32')throw Error('Aplikasi hanya mendukung Windows.');
 if(!validFile(settings.mcpBatPath,['.bat','.cmd']))throw Error('Pilih launcher MCP Roblox (.bat/.cmd) yang valid.');
 if(!validFile(settings.cloudflaredPath,['.exe']))throw Error('Pilih cloudflared.exe resmi yang telah diverifikasi.');
 if(!fs.existsSync(helper()))throw Error('JobRunner.exe belum dibangun.');
 if(!await studioOpen())throw Error('Buka Roblox Studio terlebih dahulu.');
 await portFree();
 if(!fs.existsSync(path.join(__dirname,'node_modules','supergateway','dist','index.js')))throw Error('Supergateway tidak tersedia.');
 fs.mkdirSync(run(),{recursive:true});fs.writeFileSync(path.join(run(),'mcp-launch.cmd'),LAUNCHER,'ascii');
 return {token:secureToken()};
}
function gateway(){
 const entry=path.join(__dirname,'node_modules','supergateway','dist','index.js');
 let listening=false;
 const job=managed(helper(),process.execPath,gatewayArgs(entry),run(),childEnv({ELECTRON_RUN_AS_NODE:'1',SUPERGATEWAY_API_KEY:token,RMB_MCP_BAT:settings.mcpBatPath}),line=>{
  // Raw child logs can contain credentials, commands or Roblox payloads. Retain only fixed events.
  if(/\bListening on port 8000\b/.test(line))listening=true;
  if(/RMB_JOB_ERROR/.test(line))log('JobRunner gateway gagal memulai proses.');
  if(/EADDRINUSE/.test(line))log('Port 8000 sedang digunakan.');
 });
 Object.defineProperty(job,'listening',{get:()=>listening});
 return job;
}
function tunnel(receive){
 return managed(helper(),settings.cloudflaredPath,['tunnel','--no-autoupdate','--url','http://127.0.0.1:8000'],run(),childEnv(),line=>{
  receive(line);
  if(/RMB_JOB_ERROR/.test(line))log('JobRunner tunnel gagal memulai proses.');
 });
}
const idle=()=>!controller.run&&!quitting;
function handler(name,fn){
 ipcMain.handle(name,async(event,...args)=>{
  if(!win||event.sender!==win.webContents||event.senderFrame?.url!==page||event.senderFrame?.routingId!==win.webContents.mainFrame.routingId||event.senderFrame?.processId!==win.webContents.mainFrame.processId||args.length)throw Error('IPC ditolak.');
  try{return {ok:true,value:await fn()};}
  catch(e){const message=redact(e.message,[token]);log(message);return {ok:false,error:message};}
 });
}
function clearClipboard(){
 clearTimeout(clipboardTimer);
 try{if(token&&clipboard.readText()===token)clipboard.clear();}catch{}
}
function register(){
 handler('snapshot',()=>({paths:{mcp:settings.mcpBatPath,cloud:settings.cloudflaredPath},state:controller.state,logs}));
 handler('connect',()=>{if(quitting||browsing)throw Error('Tunggu operasi saat ini selesai.');controller.start();});
 handler('stop',()=>controller.stop());
 handler('rotate',async()=>{if(!idle()||browsing)throw Error('Stop koneksi sebelum rotasi.');clearClipboard();secureToken(true);log('Token baru dibuat. Perbarui Muse Connector.');});
 handler('copy-token',()=>{if(controller.state.phase!=='connected'||!token)throw Error('Connect dahulu.');clipboard.writeText(token);clearTimeout(clipboardTimer);clipboardTimer=setTimeout(clearClipboard,60000);});
 handler('copy-url',()=>{if(controller.state.phase!=='connected'||!controller.state.url)throw Error('URL belum siap.');clipboard.writeText(controller.state.url);});
 handler('copy-diagnostics',()=>clipboard.writeText(logs.join('\n')));
 for(const [name,key,extensions] of [['browse-mcp','mcpBatPath',['bat','cmd']],['browse-cloud','cloudflaredPath',['exe']]]){
  handler(name,async()=>{
   if(!idle()||browsing)throw Error('Stop koneksi dahulu.');
   browsing=true;
   try{
    const result=await dialog.showOpenDialog(win,{properties:['openFile'],filters:[{name:'File',extensions}]});
    if(result.canceled)return null;
    const p=result.filePaths[0];if(!validFile(p,extensions.map(ext=>'.'+ext)))throw Error('File tidak valid.');
    settings[key]=p;save();return p;
   }finally{browsing=false;}
  });
 }
}
if(!app.requestSingleInstanceLock()){app.quit();}
else{
 app.on('second-instance',()=>{if(win){if(win.isMinimized())win.restore();win.focus();}});
 app.whenReady().then(()=>{
  try{
   load();
   controller=new Controller({launchGateway:gateway,launchTunnel:tunnel,preflight,notify:publish,log});
   register();
   win=new BrowserWindow({width:760,height:730,minWidth:650,minHeight:560,webPreferences:{preload:path.join(__dirname,'preload.js'),contextIsolation:true,nodeIntegration:false,sandbox:true,devTools:false}});
   win.setContentProtection(true);
   win.webContents.setWindowOpenHandler(()=>({action:'deny'}));
   win.webContents.on('will-navigate',e=>e.preventDefault());
   session.defaultSession.setPermissionRequestHandler((_wc,_permission,callback)=>callback(false));
   session.defaultSession.setPermissionCheckHandler(()=>false);
   win.webContents.on('render-process-gone',()=>app.quit());
   win.on('close',e=>{if(!quitAllowed){e.preventDefault();app.quit();}});
   win.loadFile(path.join(__dirname,'index.html')).catch(()=>app.quit());
  }catch(e){dialog.showErrorBox('Roblox Muse Bridge','Gagal memulai aplikasi. Periksa settings.json atau lakukan instalasi ulang.');quitAllowed=true;app.quit();}
 });
 app.on('before-quit',e=>{
  if(quitAllowed)return;e.preventDefault();if(quitting)return;quitting=true;
  (async()=>{try{await controller?.stop();await controller?.cleanup();}catch{dialog.showErrorBox('Cleanup','Cleanup belum terkonfirmasi; JobRunner akan ditutup bersama aplikasi.');}finally{clearClipboard();quitAllowed=true;app.quit();}})();
 });
 app.on('window-all-closed',()=>app.quit());
}

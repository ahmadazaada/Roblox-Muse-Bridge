'use strict';
const {LOCAL,verify,probe,parseTunnel,delay}=require('./core');
class Controller {
 constructor({launchGateway,launchTunnel,preflight,notify,log,check=verify,health=probe,sleep=delay}){
  Object.assign(this,{launchGateway,launchTunnel,preflight,notify,log,check,health,sleep});
  this.state={phase:'idle',local:false,registered:false,url:'',changed:false,message:'Buka Roblox Studio, lalu klik Connect.'};
 }
 set(p){Object.assign(this.state,p);this.notify({...this.state});}
 start(){
  if(this.run)return;
  const abort=new AbortController();this.abort=abort;
  this.set({phase:'starting',local:false,registered:false,url:'',changed:false,message:'Memeriksa prasyarat...'});
  this.run=this.cycle(abort.signal).catch(e=>{
   if(!abort.signal.aborted){this.log(e.message);this.set({phase:'error',message:e.message});}
  }).finally(async()=>{
   try{await this.cleanup();}
   catch(e){this.log(e.message);this.set({phase:'error',message:e.message});}
   this.run=null;this.abort=null;
   this.set({local:false,registered:false,url:'',phase:this.state.phase==='error'?'error':'idle',message:this.state.phase==='error'?this.state.message:'Koneksi dihentikan.'});
  });
 }
 async stop(){
  if(!this.run)return;
  this.set({phase:'stopping',url:'',message:'Menghentikan proses...'});
  this.abort.abort();await this.run;
 }
 async cleanup(){
  const results=[];
  for(const name of ['tunnel','gateway']){
   if(this[name]){try{await this[name].stop();this[name]=null;}catch(e){results.push(e.message);}}
  }
  if(results.length)throw Error(results.join('; '));
 }
 async wait(ms,signal){await this.sleep(ms,undefined,{signal});signal.throwIfAborted();}
 async retry(fn,ms,signal,alive){
  const end=Date.now()+ms;let last;
  do {
   signal.throwIfAborted();
   if(!alive())throw Error('Proses berhenti sebelum siap.');
   try{const result=await fn();signal.throwIfAborted();return result;}
   catch(e){last=e;if(e.message.startsWith('SECURITY:'))throw e;}
   await this.wait(1000,signal);
  }while(Date.now()<end);
  throw Error('Pemeriksaan MCP gagal: '+(last?.message||'timeout'));
 }
 async cycle(signal){
  if(this.gateway||this.tunnel)throw Error('Proses lama belum dibersihkan. Tutup aplikasi terlebih dahulu.');
  const {token}=await this.preflight();signal.throwIfAborted();
  this.set({message:'Menjalankan Supergateway...'});
  this.gateway=this.launchGateway();
  const local=await this.retry(async()=>{
   if(!this.gateway.ready||!this.gateway.listening)throw Error('Gateway belum listening.');
   return this.check(LOCAL,token,signal);
  },45000,signal,()=>!this.gateway.dead);
  this.log('MCP lokal: initialize HTTP 200, token kosong/salah ditolak; '+local.toolCount+' tools pada halaman pertama.');
  this.set({local:true,message:'Menjalankan Cloudflare Tunnel...'});
  let lastUrl=this.lastUrl||'', failures=0;
  while(!signal.aborted){
   if(this.gateway.dead)throw Error('Supergateway berhenti. Klik Connect lagi.');
   if(failures>0){await this.retry(()=>this.check(LOCAL,token,signal),15000,signal,()=>!this.gateway.dead);}
   let candidate='',registered=false;
   try{
    this.tunnel=this.launchTunnel(line=>{
     const parsed=parseTunnel(line);
     if(parsed.url)candidate=parsed.url;
     if(parsed.registered)registered=true;
    });
    const remote=await this.retry(async()=>{
     if(!this.tunnel.ready||!candidate||!registered)throw Error('Tunnel belum terdaftar.');
     return this.check(candidate,token,signal);
    },60000,signal,()=>!this.tunnel.dead&&!this.gateway.dead);
    if(this.tunnel.dead||this.gateway.dead)throw Error('Proses berhenti.');
    const changed=!!lastUrl&&lastUrl!==candidate;
    lastUrl=candidate;this.lastUrl=candidate;
    this.log('MCP publik: initialize HTTP 200, token kosong/salah ditolak; '+remote.toolCount+' tools pada halaman pertama.');
    this.set({phase:'connected',registered:true,url:candidate,changed:this.state.changed||changed,message:changed?'URL berubah. Perbarui Muse Connector.':'MCP siap. Salin URL dan token ke Muse.'});
    let misses=0, ticks=0;
    while(!this.tunnel.dead&&!this.gateway.dead){
     await this.wait(1000,signal);
     if(++ticks<45)continue;
     ticks=0;
     try{
      await this.health(LOCAL,token,signal);await this.health(candidate,token,signal,'missing');await this.health(candidate,token,signal,'wrong');await this.health(candidate,token,signal);signal.throwIfAborted();
      misses=0;failures=0;
      this.set({phase:'connected',url:candidate,registered:true,message:this.state.changed?'URL berubah. Perbarui Muse Connector.':'MCP siap. Salin URL dan token ke Muse.'});
     }catch(e){
      signal.throwIfAborted();
      if(e.message.startsWith('SECURITY:'))throw e;
      this.set({phase:'reconnecting',url:'',registered:false,message:'Koneksi terganggu; memeriksa ulang...'});
      if(++misses>=2)throw Error('Pemeriksaan berkala gagal.');
      ticks=40;
     }
    }
    throw Error('Proses tunnel/gateway berhenti.');
   }catch(e){
    signal.throwIfAborted();
    if(e.message.startsWith('SECURITY:'))throw e;
    this.log('Tunnel belum siap atau terputus. '+e.message);
    this.set({phase:'reconnecting',registered:false,url:'',message:'Mencoba menyambung ulang...'});
   }
   if(this.tunnel){await this.tunnel.stop();this.tunnel=null;}
   if(this.gateway.dead)throw Error('Supergateway berhenti. Klik Connect lagi.');
   if(++failures>5)throw Error('Batas percobaan tunnel tercapai. Periksa jaringan lalu Connect.');
   await this.wait([2000,4000,8000,16000,30000][failures-1]+Math.floor(Math.random()*500),signal);
  }
 }
}
module.exports={Controller};

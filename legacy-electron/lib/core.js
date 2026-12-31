'use strict';
const net=require('node:net');
const crypto=require('node:crypto');
const {spawn}=require('node:child_process');
const {setTimeout:delay}=require('node:timers/promises');
const LOCAL='http://127.0.0.1:8000/mcp';
const LAUNCHER='@echo off\r\nsetlocal DisableDelayedExpansion\r\nset "SUPERGATEWAY_API_KEY="\r\nset "SUPERGATEWAY_API_KEY_FILE="\r\n"%RMB_MCP_BAT%"\r\n';
const gatewayArgs=entry=>[entry,'--stdio','cmd.exe /d /v:off /c mcp-launch.cmd','--outputTransport','streamableHttp','--host','127.0.0.1','--port','8000','--logLevel','info'];
function winQuote(value){
 const s=String(value);
 return '"'+s.replace(/(\\*)"/g,'$1$1\\"').replace(/(\\+)$/,'$1$1')+'"';
}
function childEnv(add={}){
 const env={...process.env};
 for(const k of Object.keys(env)) if(/^(SUPERGATEWAY_|RMB_|NODE_OPTIONS$|NODE_PATH$|ELECTRON_RUN_AS_NODE$)/i.test(k)) delete env[k];
 return {...env,...add};
}
function parseTunnel(line){
 const m=/\bhttps:\/\/([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)\.trycloudflare\.com(?=$|[\s/|,"'])/i.exec(line);
 return {url:m?'https://'+m[1].toLowerCase()+'.trycloudflare.com/mcp':null,registered:/Registered tunnel connection/i.test(line)};
}
function redact(s, secrets=[]){
 s=String(s);
 for(const secret of secrets) if(secret) s=s.split(secret).join('[REDACTED]');
 return s.replace(/\bBearer\s+[^\s,"']+/gi,'Bearer [REDACTED]').replace(/(SUPERGATEWAY_API_KEY\s*[=:]\s*)[^\s,"']+/gi,'$1[REDACTED]');
}
function lineReader(stream,receive){
 let pending='',dropping=false;
 stream.setEncoding('utf8');
 stream.on('data',chunk=>{
  for(const part of chunk.match(/[^\n]*\n|[^\n]+/g)||[]){
   if(!dropping) { pending+=part; if(pending.length>8192){pending='';dropping=true;} }
   if(part.endsWith('\n')){if(!dropping) receive(pending.trim());pending='';dropping=false;}
  }
 });
 stream.on('end',()=>{if(pending&&!dropping)receive(pending.trim());});
}
function managed(helper,exe,args,cwd,env,onLine){
 const proc=spawn(helper,[],{cwd,env:{...env,RMB_JOB_EXE:exe,RMB_JOB_CMD:[exe,...args].map(winQuote).join(' ')},windowsHide:true,stdio:['pipe','pipe','pipe']});
 const state={proc,dead:false,ready:false,exit:null};
 proc.stdin.on('error',()=>{});
 for(const stream of [proc.stdout,proc.stderr]) lineReader(stream,line=>{if(line==='RMB_JOB_READY')state.ready=true;onLine(line);});
 state.exit=new Promise(resolve=>{
  proc.once('error',()=>{state.dead=true;resolve();});
  proc.once('exit',()=>{state.dead=true;resolve();});
 });
 state.stop=async()=>{
  if(!state.dead) proc.stdin.end();
  await Promise.race([state.exit,delay(5000,undefined,{ref:false})]);
  if(!state.dead) { proc.kill(); await Promise.race([state.exit,delay(3000,undefined,{ref:false})]); }
  if(!state.dead) throw Error('JobRunner tidak berhenti. Tutup aplikasi dan periksa proses secara manual.');
 };
 return state;
}
async function portFree(port=8000){
 const server=net.createServer();
 await new Promise((resolve,reject)=>{
  server.once('error',()=>reject(Error('Port '+port+' tidak tersedia. Hentikan gateway lama secara manual; aplikasi tidak akan membunuh proses lain.')));
  server.listen({host:'127.0.0.1',port,exclusive:true},()=>server.close(resolve));
 });
}
const initBody=id=>({jsonrpc:'2.0',id,method:'initialize',params:{protocolVersion:'2024-11-05',capabilities:{},clientInfo:{name:'Roblox Muse Bridge',version:'0.2.0'}}});
function validateRpc(data,id){
 if(data?.jsonrpc!=='2.0'||data.id!==id||data.error||data.result?.serverInfo?.name!=='RobloxStudio'||typeof data.result.protocolVersion!=='string') throw Error('Respons initialize bukan RobloxStudio MCP yang valid.');
 return data.result;
}
async function readRpc(response,id,validate=validateRpc){
 const type=response.headers.get('content-type')||'';
 if(type.includes('application/json')){
  const reader=response.body.getReader(); let bytes=0;const chunks=[];
  try {for(;;){const {done,value}=await reader.read();if(done)break;bytes+=value.length;if(bytes>262144)throw Error('Respons MCP terlalu besar.');chunks.push(Buffer.from(value));}let obj;try{obj=JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{throw Error('JSON MCP tidak valid.');}return validate(obj,id);}
  finally{await reader.cancel().catch(()=>{});}
 }
 if(!type.includes('text/event-stream'))throw Error('Content-Type MCP tidak valid.');
 const reader=response.body.getReader(), decoder=new TextDecoder();let pending='',bytes=0;
 try{
  for(;;){const {done,value}=await reader.read();if(done)break;bytes+=value.length;if(bytes>262144)throw Error('Respons MCP terlalu besar.');pending+=decoder.decode(value,{stream:true});
   let m;while((m=/\r?\n\r?\n/.exec(pending))){const event=pending.slice(0,m.index);pending=pending.slice(m.index+m[0].length);const data=event.split(/\r?\n/).filter(l=>l.startsWith('data:')).map(l=>l.slice(5).trimStart()).join('\n');if(data){let obj;try{obj=JSON.parse(data);}catch{continue;}if(obj.id===id)return validate(obj,id);}}
  }
  throw Error('Tidak ada respons initialize SSE.');
 }finally{await reader.cancel().catch(()=>{});}
}
async function probe(url,token,signal,mode='valid'){
 if(url!==LOCAL&&!/^https:\/\/[a-z0-9-]+\.trycloudflare\.com\/mcp$/.test(url)) throw Error('URL MCP ditolak.');
 const id=crypto.randomUUID(),headers={'Content-Type':'application/json',Accept:'application/json, text/event-stream'};
 if(mode!=='missing')headers.Authorization='Bearer '+(mode==='wrong'?'invalid-'+crypto.randomUUID():token);
 const res=await fetch(url,{method:'POST',headers,body:JSON.stringify(initBody(id)),redirect:'error',signal:AbortSignal.any([signal,AbortSignal.timeout(8000)])});
 if(mode!=='valid'){await res.body?.cancel();if(res.status>=200&&res.status<300)throw Error('SECURITY: endpoint menerima token kosong/salah.');if(![401,403].includes(res.status))throw Error('Pemeriksaan autentikasi HTTP '+res.status);return;}
 if(res.status!==200){await res.body?.cancel();throw Error('MCP HTTP '+res.status);}
 return readRpc(res,id);
}
async function discover(url,token,signal,protocolVersion){
 if(url!==LOCAL&&!/^https:\/\/[a-z0-9-]+\.trycloudflare\.com\/mcp$/.test(url))throw Error('URL MCP ditolak.');
 const id=crypto.randomUUID();
 const res=await fetch(url,{method:'POST',headers:{'Content-Type':'application/json',Accept:'application/json, text/event-stream',Authorization:'Bearer '+token,'MCP-Protocol-Version':protocolVersion},body:JSON.stringify({jsonrpc:'2.0',id,method:'tools/list',params:{}}),redirect:'error',signal:AbortSignal.any([signal,AbortSignal.timeout(10000)])});
 if(res.status!==200){await res.body?.cancel();throw Error('tools/list HTTP '+res.status);}
 return readRpc(res,id,(obj,expected)=>{
  if(obj?.jsonrpc!=='2.0'||obj.id!==expected||obj.error||!Array.isArray(obj.result?.tools)||!obj.result.tools.some(t=>t?.name==='list_roblox_studios'))throw Error('Tool discovery Roblox tidak valid.');
  return obj.result.tools.length;
 });
}
async function verify(url,token,signal){
 await probe(url,token,signal,'missing');await probe(url,token,signal,'wrong');
 const result=await probe(url,token,signal);
 return {...result,toolCount:await discover(url,token,signal,result.protocolVersion)};
}
module.exports={LOCAL,LAUNCHER,gatewayArgs,winQuote,childEnv,parseTunnel,redact,lineReader,managed,portFree,validateRpc,readRpc,probe,discover,verify,delay};

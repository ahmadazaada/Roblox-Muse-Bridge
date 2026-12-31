// Independent DNS/TCP/TLS checks. Endpoint via stdin, no secrets, no host or IP
// in output. Does not register a tunnel or launch/stop any process.
const dns = require('node:dns').promises;
const net = require('node:net');
const tls = require('node:tls');
const { performance } = require('node:perf_hooks');
const events=[];
const known=new Set(['ENOTFOUND','EAI_AGAIN','ETIMEDOUT','ECONNREFUSED','ECONNRESET','EHOSTUNREACH','ENETUNREACH','CERT_HAS_EXPIRED','UNABLE_TO_VERIFY_LEAF_SIGNATURE','SELF_SIGNED_CERT_IN_CHAIN','ERR_TLS_CERT_ALTNAME_INVALID','DEPTH_ZERO_SELF_SIGNED_CERT','ERR_SSL_WRONG_VERSION_NUMBER']);
function timed(stage, fn){
  const start=performance.now();
  return fn().then(value=>{events.push({stage,code:'ok',elapsed_ms:Math.round(performance.now()-start)});return value}, error=>{
    events.push({stage,code:known.has(error?.code)?error.code:'network_error',elapsed_ms:Math.round(performance.now()-start)});throw Error('stage failed');
  });
}
function withDeadline(work,ms){
  let timer;return Promise.race([work,new Promise((_,reject)=>timer=setTimeout(()=>reject(Object.assign(Error(),{code:'ETIMEDOUT'})),ms))]).finally(()=>clearTimeout(timer));
}
function socketCheck(factory,event){
  return new Promise((resolve,reject)=>{
    let socket;
    const finish=error=>{socket?.destroy();error?reject(error):resolve()};
    socket=factory();socket.setTimeout(5000,()=>finish(Object.assign(Error(),{code:'ETIMEDOUT'})));
    socket.once('error',finish);socket.once(event,()=>finish());
  });
}
async function main(){
  let input='';
  for await (const part of process.stdin) {
    input+=part;
    if(input.length>2048)throw Error('invalid input');
  }
  const local=/^http:\/\/127\.0\.0\.1:(\d{1,5})\/mcp$/.exec(input.trim());
  const quick=/^https:\/\/([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.trycloudflare\.com)\/mcp$/.exec(input.trim());
  if(!local&&!quick)throw Error('invalid endpoint');
  const port=local?Number(local[1]):443;
  if(port<1||port>65535)throw Error('invalid port');
  const host=quick?quick[1]:'127.0.0.1';
  if(quick)await timed('dns',()=>withDeadline(dns.lookup(host,{all:true}),5000));
  await timed('tcp',()=>socketCheck(()=>net.connect({host,port}),'connect'));
  if(quick)await timed('tls',()=>socketCheck(()=>tls.connect({host,port,servername:host,rejectUnauthorized:true}),'secureConnect'));
}
main().then(()=>{console.log(JSON.stringify({events}));process.exit(0)},()=>{console.log(JSON.stringify({events,verified:false}));process.exit(1)});

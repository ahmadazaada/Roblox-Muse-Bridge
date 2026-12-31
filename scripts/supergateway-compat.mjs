// Explicit integration test against locked Supergateway 4.5.0 and disposable
// synthetic STDIO backend. No Roblox, Cloudflare or public network use.
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { once } from 'node:events';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
if (process.platform === 'win32') {
  throw new Error('Use the native fixture on Windows. Supergateway can invoke PID-based taskkill.');
}
const root = fileURLToPath(new URL('../', import.meta.url));
const legacy = path.join(root, 'legacy-electron');
const token = 'a'.repeat(64);
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener,'listening');
const port = listener.address().port;
await new Promise((resolve,reject)=>listener.close(err=>err?reject(err):resolve()));
const env = Object.fromEntries(Object.entries(process.env).filter(([k])=>!(/^(SUPERGATEWAY_|RMB_|NODE_OPTIONS$|NODE_PATH$|ELECTRON_RUN_AS_NODE$)/i.test(k))));
const gateway = spawn(process.execPath,[path.join(legacy,'node_modules','supergateway','dist','index.js'),'--stdio','node tests/mock-mcp.cjs','--outputTransport','streamableHttp','--host','127.0.0.1','--port',String(port)],{cwd:legacy,env:{...env,SUPERGATEWAY_API_KEY:token},stdio:['ignore','pipe','pipe'],windowsHide:true});
let ready = false;
let pending = '';
const observe = chunk => {
  pending = (pending+String(chunk)).slice(-4096);
  if(pending.includes('Listening on port '+port)) ready=true;
};
gateway.stdout.on('data',observe);gateway.stderr.on('data',observe);
try {
  for(let i=0;i<100&&!ready;i++){
    if(gateway.exitCode!==null) throw Error('Fixture gateway exited');
    await new Promise(r=>setTimeout(r,100));
  }
  assert.ok(ready,'Fixture gateway not listening');
  const probe=spawn('cargo',['run','--locked','--quiet','-p','bridge-core','--bin','probe'],{cwd:root,stdio:['pipe','pipe','pipe'],windowsHide:true});
  let output=''; probe.stdout.on('data',d=>{output+=d; if(output.length>100000)probe.kill()});
  // Diagnostic stderr may include toolchain messages. Never forward it.
  probe.stderr.resume();
  probe.stdin.end(JSON.stringify({endpoint:'http://127.0.0.1:'+port+'/mcp',token}));
  const timeout=setTimeout(()=>probe.kill(),60000);
  let code;
  try{[code]=await once(probe,'close')}finally{clearTimeout(timeout)}
  const result=JSON.parse(output);
  assert.equal(code,0,JSON.stringify(result));
  assert.equal(result.verified,true);
  assert.equal(result.discovered_first_page,1);
  console.log('PASS Rust verifier -> Supergateway 4.5.0 -> synthetic STDIO. '+JSON.stringify(result.events));
}finally{
  if(gateway.exitCode===null && gateway.signalCode===null){gateway.kill();await once(gateway,'exit')}
}

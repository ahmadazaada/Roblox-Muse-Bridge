'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const path=require('node:path');
const {LOCAL,verify,portFree,delay,childEnv}=require('../lib/core');
test('real Supergateway 4.5.0 with mock STDIO backend: wrong/missing auth, initialize, tools/list', {timeout:25000},async()=>{
 await portFree();const token='fixture-only-token';
 const entry=path.resolve(__dirname,'../node_modules/supergateway/dist/index.js');
 // Fixed relative path avoids machine-specific shell quoting in this mock.
 const child=spawn(process.execPath,[entry,'--stdio','node tests/mock-mcp.cjs','--outputTransport','streamableHttp','--host','127.0.0.1','--port','8000'],{cwd:path.resolve(__dirname,'..'),env:childEnv({SUPERGATEWAY_API_KEY:token}),stdio:['ignore','pipe','pipe']});
 let output='';for(const stream of [child.stdout,child.stderr])stream.on('data',d=>output+=d);
 try{
  for(let i=0;i<100&&!output.includes('Listening on port 8000');i++){if(child.exitCode!==null)throw Error('Gateway exited '+output);await delay(100);}
  assert.match(output,/Listening on port 8000/);
  const result=await verify(LOCAL,token,new AbortController().signal);
  assert.equal(result.serverInfo.version,'mock');assert.equal(result.toolCount,1);
 }finally{
  child.kill();if(child.exitCode===null&&child.signalCode===null)await new Promise(r=>child.once('exit',r));
 }
});
test('an unauthenticated HTTP 200 is a security failure',async()=>{
 const server=require('node:http').createServer((_req,res)=>res.writeHead(200).end('unexpected'));
 await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(8000,'127.0.0.1',resolve);});
 try{await assert.rejects(verify(LOCAL,'fixture',new AbortController().signal),/SECURITY:/);}
 finally{await new Promise(r=>server.close(r));}
});

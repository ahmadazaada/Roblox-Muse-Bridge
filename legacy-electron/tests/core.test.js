'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {PassThrough}=require('node:stream');
const net=require('node:net');
const {parseTunnel,redact,lineReader,winQuote,LAUNCHER,gatewayArgs,childEnv,portFree,readRpc}=require('../lib/core');
test('exact quick tunnel hostname and registration',()=>{
 assert.deepEqual(parseTunnel('INF | https://hello-world.trycloudflare.com |'),{url:'https://hello-world.trycloudflare.com/mcp',registered:false});
 assert.equal(parseTunnel('Registered tunnel connection connIndex=0').registered,true);
 for(const s of ['http://a.trycloudflare.com','https://a.trycloudflare.com.evil.net','https://a.trycloudflare.com@evil.net','https://-a.trycloudflare.com'])assert.equal(parseTunnel(s).url,null);
});
test('line framing handles split URLs, CRLF and oversized lines',async()=>{
 const stream=new PassThrough(),lines=[];lineReader(stream,l=>lines.push(l));
 stream.write('https://hello');stream.write('.trycloudflare.com\r\n');stream.write('x'.repeat(9000));stream.end('\nRegistered tunnel connection\n');
 await new Promise(r=>stream.on('end',r));
 assert.deepEqual(lines,['https://hello.trycloudflare.com','Registered tunnel connection']);
});
test('Windows argv quoting and fixed shell command',()=>{
 assert.equal(winQuote('C:\\Program Files\\a.exe'),'"C:\\Program Files\\a.exe"');
 assert.equal(winQuote('a"b'),'"a\\"b"');
 assert.equal(winQuote('C:\\dir\\'),'"C:\\dir\\\\"');
 assert.equal(gatewayArgs('C:\\path & spaces\\index.js')[0],'C:\\path & spaces\\index.js');
 assert.equal(gatewayArgs('x')[2],'cmd.exe /d /v:off /c mcp-launch.cmd');
 assert.match(LAUNCHER,/"%RMB_MCP_BAT%"/);assert.doesNotMatch(LAUNCHER,/\bcall\b/i);
});
test('auth env isolation and redaction',()=>{
 process.env.SUPERGATEWAY_API_KEY_FILE='old';process.env.SUPERGATEWAY_API_KEY='old';
 try{const env=childEnv({SUPERGATEWAY_API_KEY:'fresh'});assert.equal(env.SUPERGATEWAY_API_KEY,'fresh');assert.equal(env.SUPERGATEWAY_API_KEY_FILE,undefined);assert.equal(childEnv().SUPERGATEWAY_API_KEY,undefined);}
 finally{delete process.env.SUPERGATEWAY_API_KEY_FILE;delete process.env.SUPERGATEWAY_API_KEY;}
 assert.equal(redact('abc secret Bearer other SUPERGATEWAY_API_KEY=third',['secret']),'abc [REDACTED] Bearer [REDACTED] SUPERGATEWAY_API_KEY=[REDACTED]');
});
test('port conflict preserves existing listener',async()=>{
 const server=net.createServer();await new Promise(r=>server.listen(0,'127.0.0.1',r));
 const port=server.address().port;
 try{await assert.rejects(portFree(port),/Port/);assert.equal(server.listening,true);}
 finally{await new Promise(r=>server.close(r));}
 await portFree(port);
});
const rpc={jsonrpc:'2.0',id:'abc',result:{serverInfo:{name:'RobloxStudio'},protocolVersion:'2024-11-05'}};
test('JSON and SSE validate identity, id, error and content type',async()=>{
 assert.equal((await readRpc(new Response(JSON.stringify(rpc),{headers:{'content-type':'application/json'}}),'abc')).serverInfo.name,'RobloxStudio');
 const stream=new ReadableStream({start(c){c.enqueue(new TextEncoder().encode('data: {"id":"ignored"}\r\n\r\ndata: '+JSON.stringify(rpc)+'\r\n\r\n'));}});
 assert.equal((await readRpc(new Response(stream,{headers:{'content-type':'text/event-stream'}}),'abc')).protocolVersion,'2024-11-05');
 await assert.rejects(readRpc(new Response(JSON.stringify(rpc),{headers:{'content-type':'application/json'}}),'wrong'),/valid/);
 await assert.rejects(readRpc(new Response('<html>ok</html>'),'abc'),/Content-Type/);
});

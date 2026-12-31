'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {Controller}=require('../lib/controller');
const {delay}=require('../lib/core');
const until=async f=>{for(let i=0;i<200;i++){if(f())return;await delay(5);}throw Error('state timeout');};
function fixture(overrides={}){
 const states=[],jobs=[],checks=[];
 function job(){const j={ready:true,listening:true,dead:false,stop:async()=>{j.dead=true;}};jobs.push(j);return j;}
 let tunnelNumber=0;
 const c=new Controller({preflight:async()=>({token:'fake'}),launchGateway:job,launchTunnel:cb=>{const j=job();cb('https://test-'+(++tunnelNumber)+'.trycloudflare.com');cb('Registered tunnel connection');return j;},check:async url=>{checks.push(url);return{toolCount:1};},health:async()=>{},sleep:(_ms,_v,opts)=>delay(2,undefined,opts),notify:s=>states.push(s),log:()=>{},...overrides});
 return {c,states,jobs,checks};
}
test('single connection, verified public URL then stop and clear',async()=>{
 const {c,jobs,checks}=fixture();c.start();c.start();await until(()=>c.state.phase==='connected');
 assert.equal(jobs.length,2);assert.equal(checks.length,2);assert.match(c.state.url,/test-1/);
 await c.stop();assert.equal(c.state.phase,'idle');assert.equal(c.state.url,'');assert.ok(jobs.every(j=>j.dead));
});
test('tunnel exit recovers and warns on changed hostname',async()=>{
 const {c,jobs}=fixture();c.start();await until(()=>c.state.phase==='connected');jobs[1].dead=true;
 await until(()=>c.state.phase==='connected'&&c.state.changed);
 assert.match(c.state.url,/test-2/);await c.stop();
});
test('auth failure refuses exposure and cleans up',async()=>{
 const {c,jobs}=fixture({check:async()=>{throw Error('SECURITY: invalid auth');}});c.start();await until(()=>!c.run);
 assert.equal(c.state.phase,'error');assert.equal(c.state.url,'');assert.ok(jobs.every(j=>j.dead));assert.equal(jobs.length,1);
});
test('stop cancels during preflight without launching',async()=>{
 const {c,jobs}=fixture({preflight:async()=>{await delay(20);return{token:'fake'};}});
 c.start();await c.stop();assert.equal(jobs.length,0);assert.equal(c.state.phase,'idle');
});
test('public URL remains hidden until registration and successful validation',async()=>{
 let release;
 const pending=new Promise(r=>{release=r;});
 const {c}=fixture({check:async url=>{if(url.startsWith('https:'))await pending;return {toolCount:1};}});
 c.start();await until(()=>c.state.local);assert.equal(c.state.url,'');assert.notEqual(c.state.phase,'connected');
 release();await until(()=>c.state.phase==='connected');await c.stop();
});

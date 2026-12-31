// Minimal newline-delimited MCP STDIO fixture. Never contacts Roblox.
const readline=require('node:readline');
readline.createInterface({input:process.stdin}).on('line',line=>{
 const q=JSON.parse(line);if(q.id===undefined)return;
 let result;
 if(q.method==='initialize')result={protocolVersion:'2024-11-05',capabilities:{tools:{}},serverInfo:{name:'RobloxStudio',version:'mock'}};
 else if(q.method==='tools/list')result={tools:[{name:'list_roblox_studios',description:'Mock',inputSchema:{type:'object'}}]};
 else {console.log(JSON.stringify({jsonrpc:'2.0',id:q.id,error:{code:-32601,message:'Unsupported'}}));return;}
 console.log(JSON.stringify({jsonrpc:'2.0',id:q.id,result}));
});

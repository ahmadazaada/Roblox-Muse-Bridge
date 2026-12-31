const {spawn}=require('node:child_process');
const child=spawn(process.execPath,['-e','setInterval(()=>{},1000)'],{stdio:'ignore'});
child.on('spawn',()=>console.log(process.pid+','+child.pid));
setInterval(()=>{},1000);

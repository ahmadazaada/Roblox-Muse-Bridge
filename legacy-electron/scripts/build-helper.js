'use strict';
const {spawnSync}=require('node:child_process');
const path=require('node:path');
if(process.platform!=='win32') throw Error('Build the Windows JobRunner on Windows.');
const root=path.resolve(__dirname,'..');
const csc=path.join(process.env.SystemRoot||'C:\\Windows','Microsoft.NET','Framework64','v4.0.30319','csc.exe');
const result=spawnSync(csc,['/nologo','/target:exe','/platform:x64','/optimize+','/out:'+path.join(root,'native','JobRunner.exe'),path.join(root,'native','JobRunner.cs')],{stdio:'inherit',windowsHide:true});
if(result.error||result.status!==0) throw Error('JobRunner compilation failed. Install/enable .NET Framework 4.8.');

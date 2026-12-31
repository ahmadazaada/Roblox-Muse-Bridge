'use strict';
const {contextBridge,ipcRenderer}=require('electron');
const invoke=name=>()=>ipcRenderer.invoke(name);
contextBridge.exposeInMainWorld('bridge',{
 snapshot:invoke('snapshot'),connect:invoke('connect'),stop:invoke('stop'),
 rotate:invoke('rotate'),copyToken:invoke('copy-token'),copyUrl:invoke('copy-url'),
 copyDiagnostics:invoke('copy-diagnostics'),browseMcp:invoke('browse-mcp'),browseCloud:invoke('browse-cloud'),
 onState:cb=>ipcRenderer.on('state',(_e,v)=>cb(v)),
 onLogs:cb=>ipcRenderer.on('logs',(_e,v)=>cb(v))
});

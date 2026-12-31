// Run only with the verified Electron release. Use the same static frontend
// as Tauri, without a preload, backend, web access or persistent user profile.
const { app, BrowserWindow, protocol, net } = require('electron');
const { pathToFileURL } = require('node:url');
const path = require('node:path');
const profile = process.env.RMB_MEASURE_PROFILE;
if (!profile || !path.isAbsolute(profile)) throw new Error('Missing test profile');
app.setPath('userData', profile);
app.setPath('sessionData', profile);
protocol.registerSchemesAsPrivileged([{ scheme: 'benchmark', privileges: { standard: true, secure: true } }]);
app.on('window-all-closed', () => app.quit());
app.whenReady().then(async () => {
  protocol.handle('benchmark', request => {
    const url = new URL(request.url);
    if (url.hostname !== 'app' || !['/index.html', '/main.js', '/styles.css', '/locale.js'].includes(url.pathname)) {
      return new Response(null, { status: 404 });
    }
    return net.fetch(pathToFileURL(path.join(__dirname, '../dist', url.pathname)).href);
  });
  const window = new BrowserWindow({
    title: 'Roblox Muse Bridge', width: 680, height: 510, useContentSize: true,
    webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, devTools: false }
  });
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  window.webContents.on('will-navigate', event => event.preventDefault());
  await window.loadURL('benchmark://app/index.html');
}).catch(() => app.quit());

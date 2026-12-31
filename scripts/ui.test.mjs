import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {translations} from '../dist/locale.js';
import {runInNewContext} from 'node:vm';

test('locales include matching keys and nonempty labels', () => {
  assert.deepEqual(Object.keys(translations.id).sort(), Object.keys(translations.en).sort());
  for (const languages of Object.values(translations)) for (const label of Object.values(languages)) assert.ok(label.trim());
});
test('stale connection is cleared even when the disconnect event is missed', async () => {
  const js = await readFile(new URL('../dist/main.js', import.meta.url), 'utf8');
  const start=js.indexOf('function reasonCode(');
  const end=js.indexOf('const savedTheme',start);
  const env={phase:'ready',generation:1,statusPending:false,healthy:true,publicClientSeen:true,
    window:{__TAURI__:{core:{invoke:async()=>({running:false,healthy:false,client_seen:false,reason:'tunnel_lost'})}}},
    fail:(code,lost)=>{env.failure={code,lost}},render:()=>{}};
  await runInNewContext(js.slice(start,end)+'\ncheckConnectionStatus()',env);
  assert.deepEqual(env.failure,{code:'tunnel_lost',lost:true});
});
test('local UI scripts and no privileged shell or token access', async () => {
  const html = await readFile(new URL('../dist/index.html', import.meta.url), 'utf8');
  const js = await readFile(new URL('../dist/main.js', import.meta.url), 'utf8');
  assert.ok(html.includes('aria-live="polite"'));
  assert.ok(html.includes('lang="id"'));
  assert.ok(!html.includes('https://'));
  assert.ok(!js.includes('innerHTML'));
  assert.ok(!js.includes('result.token'));
  assert.ok(html.includes('id="copy-address" type="button" disabled'));
  assert.ok(html.includes('id="route"'));
  assert.ok(js.includes('public: !local.checked'));
  assert.ok(html.includes('id="copy" type="button" disabled'));
  assert.deepEqual([...js.matchAll(/\.invoke\s*\(\s*'([^']+)'/g)].map(m=>m[1]), ['connection_status', 'disconnect', 'connect', 'copy_token', 'authentication', 'open_studio_window']);
});

import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

const source=readFileSync(new URL('../src/page.js',import.meta.url),'utf8');
function page({origin='https://muse.ai',draft='',duplicate=false,reply='',transcript='',busy=false,anchor}={}) {
  let sends=0;
  class Field {
    get value(){return this.text;}
    set value(text){this.text=text;}
    dispatchEvent(){}
    focus(){}
  }
  const visible={getClientRects:()=>[1]};
  const field=Object.assign(new Field(),visible,{text:draft});
  const send={...visible,getAttribute:k=>k==='aria-label'?'Send':null,click:()=>sends++};
  const document={querySelectorAll(selector){
    if(selector.startsWith('textarea'))return duplicate?[field,field]:[field];
    if(selector.startsWith('main,'))return [{...visible,innerText:transcript}];
    if(selector.startsWith('[aria-busy'))return busy?[visible]:[];
    if(selector==='button')return [send];
    if(selector.startsWith('button[aria-label="Stop generating"]'))return [];
    if(selector.startsWith('button[aria-label="Copy response"]'))return [];
    if(selector==='span,p,div')return anchor?[{...visible,...anchor}]:[];
    return [{...visible,innerText:reply}];
  }};
  const run=runInNewContext(source,{location:{origin},document,HTMLTextAreaElement:Field,Event,getComputedStyle:()=>({visibility:'visible'})});
  return {run,sends:()=>sends};
}
test('Muse reads the next completed message even without a copy button',()=>{
  const row={
    innerText:'Taman Melati',
    closest:()=>null,
    querySelector:selector=>selector==='[aria-busy="false"]'
  };
  const message={contains:()=>true,nextElementSibling:row};
  const anchor={children:[],innerText:'Nama taman',closest:()=>message};
  const {run}=page({anchor,busy:true});
  assert.equal(run('read','Nama taman'),'reply:Taman Melati');
  row.closest=()=>true;
  assert.equal(run('read','Nama taman'),'waiting');
});
test('usage must be unambiguous and within range',()=>{
  assert.equal(page({reply:'Usage: 37,2%'}).run('usage','',''),'38');
  assert.equal(page({reply:'Usage: 15%\n25% used'}).run('usage','',''),'unknown');
  assert.equal(page({reply:'Usage: 105%'}).run('usage','',''),'unknown');
});
test('only a single empty composer at the intended origin is eligible',()=>{
  for(const options of [{origin:'https://example.org'},{draft:'saved'},{duplicate:true}]){
    const p=page(options);
    assert.notEqual(p.run('fill','test','x'),'filled');
    assert.equal(p.sends(),0);
  }
  const p=page();
  assert.equal(p.run('check','',''),'ready');
  assert.equal(p.run('fill','test','x'),'filled');
  assert.equal(p.run('send','changed','x'),'draft');
  assert.equal(p.sends(),0);
  assert.equal(p.run('send','test','x'),'sent');
  assert.equal(p.sends(),1);
});
test('only a stable candidate after the current prompt is eligible',()=>{
  const prompt='Halo dunia';
  const reply='Balasan baru';
  for(const options of [{transcript:'Balasan baru Halo dunia'},{transcript:'Halo dunia Balasan baru',busy:true},{transcript:'Balasan baru'}]){
    assert.equal(page({...options,reply}).run('read',prompt),'waiting');
  }
  assert.equal(page({reply,transcript:'Halo\n dunia Balasan baru'}).run('read',prompt),'reply:Balasan baru');
});
test('delivery requires the outgoing prompt in the transcript',()=>{
  assert.equal(page({transcript:'Pesan lama'}).run('delivery','Uji baru'),'waiting');
  assert.equal(page({transcript:'Uji baru'}).run('delivery','Uji baru'),'visible');
});

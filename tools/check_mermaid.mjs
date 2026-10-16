// Validates the ```mermaid blocks of a .md file. Usage: MMD=<dir with npm i mermaid@11.4.1 jsdom@25> node tools/check_mermaid.mjs docs/xx.md
import {createRequire} from 'node:module';
import {pathToFileURL} from 'node:url';
const MM=(process.env.MMD||'.')+'/node_modules/';
const require=createRequire(MM+'x.js');
const {JSDOM}=require('jsdom');
import fs from 'node:fs';
const dom=new JSDOM('<!doctype html><html><body></body></html>');
for (const k of ['Element','HTMLElement','SVGElement','Node','DOMParser','XMLSerializer','MutationObserver','getComputedStyle']) { if (dom.window[k] && !(k in globalThis)) globalThis[k]=dom.window[k]; }
globalThis.window=dom.window;globalThis.document=dom.window.document;
Object.defineProperty(globalThis,'navigator',{value:dom.window.navigator,configurable:true});
const {default:mermaid}=await import(pathToFileURL(MM+'mermaid/dist/mermaid.core.mjs').href);
mermaid.initialize({startOnLoad:false});
const md=fs.readFileSync(process.argv[2],'utf8');
const blocks=[...md.matchAll(/```mermaid\n([\s\S]*?)```/g)].map(m=>m[1]);
let bad=0;
for(const [i,b] of blocks.entries()){
  try{await mermaid.parse(b);console.log('ok  ',i+1,b.split('\n')[0].trim());}
  catch(e){bad++;console.log('FAIL',i+1,b.split('\n')[0].trim(),'\n   ',String(e.message||e).split('\n').slice(0,4).join('\n    '));}
}
console.log(blocks.length,'diagrammes,',bad,'en erreur');

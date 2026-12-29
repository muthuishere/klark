
// usage: node measure.mjs <label> fast|slow   (after ./start.sh; needs chrome-agent; uses a throwaway headless profile)
import {execFileSync} from 'node:child_process';import fs from 'node:fs';import os from 'node:os';
const WORK=process.env.WORK||os.tmpdir()+'/klark-hubperf';
const [label,mode]=process.argv.slice(2);const port=mode==='slow'?17481:17482;
const dir=WORK+'/browser/'+label+'-'+mode;fs.mkdirSync(dir+'/chromeagent',{recursive:true});fs.writeFileSync(dir+'/chromeagent/config.yaml','profile: ./profile\nheadless: true\nkeychain: false\n');
const env={...process.env,CHROME_AGENT_ID:'hubperf-'+label+mode,LOGREPO_DISABLE:'1'};
const ca=(...a)=>execFileSync('chrome-agent',a,{cwd:dir,env,encoding:'utf8',timeout:200000,maxBuffer:1<<26,stdio:['ignore','pipe','pipe']});
const ev=(js)=>{const o=ca('evalwithcsp',js).trim().split('\n').pop();try{return JSON.parse(o)}catch{return o}};
const stats=async()=>(await fetch('http://127.0.0.1:17483/stats/'+mode)).json();
const reset=()=>fetch('http://127.0.0.1:17483/reset/'+mode).then(r=>r.text());
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const helpers="const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));const until=async(f)=>{const t=performance.now();while(!f()){if(performance.now()-t>20000)return -1;await new Promise(r=>setTimeout(r,8))}return Math.round(performance.now()-t)};const ent=(s)=>[...document.querySelectorAll('.side-list a.ent')].find(a=>a.textContent.includes(s));const chatOf=(p)=>[...document.querySelectorAll('.vrow')].some(v=>(v.dataset.key||'').startsWith(p));";
const run=(js)=>ev(helpers+js);
const out={};
await reset();
ca('goto','http://127.0.0.1:'+port+'/login');
await sleep(1500);
out.load=run("const n=performance.getEntriesByType('navigation')[0];const rs=[n,...performance.getEntriesByType('resource')];return {requests:rs.length,transferKB:Math.round(rs.reduce((a,r)=>a+r.transferSize,0)/1024),jsKB:Math.round(rs.filter(r=>r.name.endsWith('.js')).reduce((a,r)=>a+r.encodedBodySize,0)/1024),jsRawKB:Math.round(rs.filter(r=>r.name.endsWith('.js')).reduce((a,r)=>a+r.decodedBodySize,0)/1024),domContentLoadedMs:Math.round(n.domContentLoadedEventEnd),fcpMs:Math.round((performance.getEntriesByName('first-contentful-paint')[0]||{}).startTime||0),files:rs.map(r=>r.name.split('/').pop()+':'+r.transferSize)}");
out.signInToListMs=run("const set=(e,v)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);e.dispatchEvent(new Event('input',{bubbles:true}))};const u=document.querySelector('input:not([type=password])'),p=document.querySelector('input[type=password]');set(u,'admin');set(p,'example-pass');await sleep(50);p.form.requestSubmit();return await until(()=>document.querySelectorAll('.side-list a.ent').length>5)");
await sleep(1000);
const A="'add checkout flow'",B="'fix flaky tests'";
await reset();
out.openAgentMs=run("ent("+A+").click();return await until(()=>chatOf('p0'))");
await sleep(2500);
let s=await stats();out.openRequests=s.requests.map(r=>r[1]+' '+r[2].replace('/api/machines','')).slice(0,8);out.openDownKB=Math.round(s.down/1024);
out.openSecondMs=run("ent("+B+").click();return await until(()=>chatOf('p1'))");
await sleep(2500);
await reset();
out.switchBackMs=run("ent("+A+").click();return await until(()=>chatOf('p0'))");
await sleep(2500);s=await stats();out.switchBackDownKB=Math.round(s.down/1024);
out.sendShownMs=run("const t=document.querySelector('.composer textarea');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(t,'please check the totals');t.dispatchEvent(new Event('input',{bubbles:true}));await sleep(100);t.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));return await until(()=>[...document.querySelectorAll('.vrow')].some(v=>v.textContent.includes('please check the totals')))");
await sleep(5000);
await reset();await sleep(20000);s=await stats();out.idle20s={requests:s.requests.length,downKB:Math.round(s.down/1024)};
run("Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});Object.defineProperty(document,'visibilityState',{configurable:true,get:()=>'hidden'});document.dispatchEvent(new Event('visibilitychange'));return 1");
await sleep(3000);await reset();await sleep(20000);s=await stats();out.hidden20s={requests:s.requests.length,downKB:Math.round(s.down/1024)};
console.log(JSON.stringify(out,null,1));
try{execFileSync('pkill',['-f',dir+'/profile'])}catch{}

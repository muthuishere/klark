
// Synthetic klark machines for measuring the hub. All names are made up.
import crypto from 'node:crypto';
const HUB=process.env.HUB||'http://127.0.0.1:17480';
const sleep=(ms)=>new Promise(r=>setTimeout(r,ms));
const projects=['web-shop','billing-api','mobile-app','docs-site','search-service','design-system'];
const names=['add checkout flow','fix flaky tests','review login page','write release notes','speed up search','tidy the styles','migrate the database','draft the guide','check error logs','update the icons','split the router','profile startup','add dark mode','cache the results','paginate orders','rename the fields','trim the bundle','retry webhooks','mask card numbers','index the archive','sort the inbox','batch the emails'];
function mkTree(hier,n){
  const ws=projects.slice(0,hier?4:3).map((p,i)=>hier?{workspace_id:'w'+i,label:p,number:i+1,session:'default',branch:'main'}:{workspace_id:'w'+i,label:p,number:i+1});
  const panes=[];
  for(let i=0;i<n;i++){const w=i%ws.length;panes.push({pane_id:'p'+i,workspace_id:'w'+w,tab_id:'t'+w,label:names[i+(hier?0:14)],agent:['claude','codex','devin','claude'][i%4],agent_status:i===5?'blocked':i%3===0?'working':'idle',cwd:'/home/dev/'+projects[w]});}
  return {workspaces:ws,tabs:ws.map((w,i)=>({tab_id:'t'+i,workspace_id:w.workspace_id,label:'agents',number:1})),panes};
}
function transcript(pane){
  const out=[];const n=pane==='p0'?250:30;
  for(let i=0;i<n;i++){
    out.push({id:pane+'u'+i,role:'user',kind:'text',text:'Step '+(i+1)+': please look at the '+projects[i%6]+' module and explain what it does.'});
    out.push({id:pane+'t'+i,role:'assistant',kind:'tool_use',tool:'Bash',input:JSON.stringify({command:'go test ./...'}),toolUseId:pane+'c'+i,summary:'go test ./...'});
    out.push({id:pane+'r'+i,role:'assistant',kind:'tool_result',tool:'Bash',text:'ok  example.com/app 0.41s',ok:true,toolUseId:pane+'c'+i});
    out.push({id:pane+'a'+i,role:'assistant',kind:'text',text:'The module reads the queue and **writes one row** per job. See https://example.com/docs.\n\n- validates input\n- retries twice\n- logs the result\n\n\`\`\`go\nfunc handle(job Job) error {\n  return store.Save(job)\n}\n\`\`\`'});
  }
  return out;
}
// An older machine (protocol 4) without transcripts: its chat is read off the screen.
async function oldMachine(name,token){
  const auth={Authorization:'Bearer '+token};
  const s=await (await fetch(HUB+'/agent/session',{method:'POST',headers:auth,body:JSON.stringify({type:'hello',protocol:4,machine_id:name,machine_name:name,klark_version:'0.9.0'})})).json();
  let seq=0,chain=Promise.resolve();const typed={},screens={};
  const push=(m)=>{chain=chain.then(()=>fetch(HUB+'/agent/push?session='+s.session_id+'&seq='+(++seq),{method:'POST',headers:auth,body:JSON.stringify(m)+'\n'}).then(r=>r.arrayBuffer())).catch(()=>{});};
  const tree={workspaces:[{workspace_id:'w0',label:'legacy-app',number:1}],tabs:[{tab_id:'t0',workspace_id:'w0'}],panes:['old screen one','old screen two'].map((l,i)=>({pane_id:'o'+i,workspace_id:'w0',tab_id:'t0',label:l,agent:'claude',agent_status:'idle',cwd:'/home/dev/legacy-app'}))};
  const scr=(p)=>screens[p]||='> look at '+p+'\n\n\u23fa The answer for '+p+' is ready.\n';
  const r=await fetch(HUB+'/agent/events?session='+s.session_id+'&after=0',{headers:auth});
  let buf='';
  for await(const c of r.body){buf+=Buffer.from(c).toString();let i;while((i=buf.indexOf('\n'))>=0){const line=buf.slice(0,i);buf=buf.slice(i+1);if(!line.trim())continue;const m=JSON.parse(line);
    if(m.type==='get_tree') push({type:'tree',rev:'r1',snapshot:tree});
    if(m.type==='get_transcript') push({type:'result',id:m.id,error:'unsupported message'});
    if(m.type==='call') push({type:'result',id:m.id,result:{read:{text:scr(m.params.pane_id||m.params.target)}}});
    if(m.type==='input') typed[m.pane_id]=m.text;
    if(m.type==='keys'&&typed[m.pane_id]){screens[m.pane_id]=scr(m.pane_id)+'\n> '+typed[m.pane_id]+'\n\n\u23fa Done on the old machine.\n';typed[m.pane_id]='';}
  }}
}
async function machine(name,token,hier,count){
  const auth={Authorization:'Bearer '+token};
  const s=await (await fetch(HUB+'/agent/session',{method:'POST',headers:auth,body:JSON.stringify({type:'hello',protocol:5,machine_id:name,machine_name:name,klark_version:'0.14.0'})})).json();
  let seq=0,chain=Promise.resolve();
  const push=(m)=>{chain=chain.then(()=>fetch(HUB+'/agent/push?session='+s.session_id+'&seq='+(++seq),{method:'POST',headers:auth,body:JSON.stringify(m)+'\n'}).then(r=>r.arrayBuffer())).catch(()=>{});};
  const tree=mkTree(hier,count),logs={},typed={};
  const log=(p)=>logs[p]||=transcript(p);
  const handle=(m)=>{
    if(m.type==='get_tree') return push(m.known_rev==='r1'?{type:'tree_unchanged',rev:'r1'}:{type:'tree',rev:'r1',snapshot:tree});
    if(m.type==='get_transcript'){const l=log(m.pane_id);const after=Number(m.after||0);return push({type:'result',id:m.id,result:{source:'jsonl',agent:tree.panes.find(p=>p.pane_id===m.pane_id)?.agent||'claude',cursor:String(l.length),items:l.slice(after)}});}
    if(m.type==='call') return push({type:'result',id:m.id,result:m.method==='feed.list'?{feeds:[]}:{read:{text:m.params?.pane_id==='p5'?'Allow this command?\n\n❯ 1. Yes\n  2. No\n':'$ '}}});
    if(m.type==='input'){typed[m.pane_id]=(typed[m.pane_id]||'')+m.text;return;}
    if(m.type==='keys'&&m.keys.includes('enter')&&typed[m.pane_id]){const t=typed[m.pane_id];typed[m.pane_id]='';const l=log(m.pane_id);setTimeout(()=>l.push({id:m.pane_id+'n'+l.length,role:'user',kind:'text',text:t}),150);setTimeout(()=>l.push({id:m.pane_id+'n'+l.length,role:'assistant',kind:'text',text:'Done.'}),1500);return;}
    if(m.type==='subscribe'){push({type:'pane_size',pane_id:m.pane_id,cols:80,rows:24});}
  };
  for(;;){
    const r=await fetch(HUB+'/agent/events?session='+s.session_id+'&after=0',{headers:auth});
    if(!r.ok) return;
    let buf='';
    try{for await(const c of r.body){buf+=Buffer.from(c).toString();let i;while((i=buf.indexOf('\n'))>=0){const line=buf.slice(0,i);buf=buf.slice(i+1);if(line.trim()){const m=JSON.parse(line);if(m.type!=='ping')handle(m);}}}}catch{}
    await sleep(500);
  }
}
machine('studio','synthetic-token-one',true,14);
machine('build-box','synthetic-token-two',false,8);
if(process.env.OLD) oldMachine('old-laptop','synthetic-token-three');


// Delay proxy: adds DELAY ms each way, counts requests and bytes. Control: GET :CTRL/stats, /reset. CUT=1 ends held responses at 60 s.
import net from 'node:net';import http from 'node:http';
const UP=17480;const stats={};const fresh=()=>({requests:[],down:0,up:0,conns:0});
function listen(port,delay,key){stats[key]=fresh();
  net.createServer((c)=>{stats[key].conns++;const u=net.connect(UP,'127.0.0.1');
    const pipe=(from,to,fn)=>{from.on('data',d=>{fn(d);setTimeout(()=>{if(!to.destroyed)to.write(d)},delay)});from.on('end',()=>setTimeout(()=>to.end(),delay));from.on('error',()=>to.destroy());from.on('close',()=>setTimeout(()=>to.destroy(),delay+50));};
    let held;
    pipe(c,u,d=>{stats[key].up+=d.length;for(const m of d.toString('latin1').matchAll(/^(GET|POST|PUT|DELETE) (\S+) HTTP/gm)){stats[key].requests.push([Date.now(),m[1],m[2]]);if(process.env.CUT){clearTimeout(held);held=setTimeout(()=>{c.destroy();u.destroy()},60000);}}});
    pipe(u,c,d=>{stats[key].down+=d.length;});
  }).listen(port,'127.0.0.1');}
listen(17481,75,'slow');listen(17482,0,'fast');
http.createServer((q,r)=>{const k=q.url.slice(-4);if(q.url.startsWith('/reset')){stats[k]=fresh();return r.end('ok')}r.end(JSON.stringify(stats[k]))}).listen(17483,'127.0.0.1');

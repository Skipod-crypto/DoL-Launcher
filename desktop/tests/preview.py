"""Offline smoke test for the built Vue bundle, not a native IPC test."""
import http.server
import os
from pathlib import Path
import subprocess
import tempfile
import threading

root = Path(__file__).resolve().parents[1]
dist = root / 'ui' / 'dist'
proof = []
probe = '''<script>
window.__TAURI__={core:{invoke: async (cmd,{op})=>{
  if(cmd!=='request')throw Error('ipc');
  if(op==='state')return {versions:[],settings:{window_size:'1440,900'}};
  if(op==='market')return {items:[{label:'示例',kind:'美化包',reason:'本地索引'}],warnings:[]};
   if(op==='policyCheck')return {verified:false,blocked:true};
  if(op==='network_get')return {mode:'auto',limit:4,mirrors:[]};
  if(op==='backups')return [];
  throw Error(op)
}}};
window.addEventListener('load',async()=>{
  const wait=()=>new Promise(r=>setTimeout(r,120));await wait();
  try {
    if(!document.querySelector('.hero')||document.querySelector('.brand small')?.textContent!=='v0.2.3-Xmas')throw Error('mount');
    const nav=document.querySelectorAll('nav button');if(nav.length!==10)throw Error('nav');
    for(const n of [1,2,3,4,5,6,7,8,9,0]){
      nav[n].click();await wait();
       if([3,4].includes(n)&&!document.querySelector('.index-note'))throw Error('index without game');
      if(!document.querySelector('main').innerText.trim()||document.querySelector('.alert'))throw Error('page'+n)
    }
    const bg=getComputedStyle(document.querySelector('.hero'),'::before').backgroundImage;
    if(!bg.includes('data:image/svg+xml'))throw Error('missing SVG');
    await fetch('/proof/10-pages-ok');
  } catch(e){await fetch('/proof/'+encodeURIComponent(String(e)))}
});</script>'''

class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self,*a,**kw):
        super().__init__(*a,directory=str(dist),**kw)
    def log_message(self,*a): pass
    def do_GET(self):
        if self.path.startswith('/proof/'):
            proof.append(self.path);self.send_response(204);self.end_headers();return
        if self.path!='/':return super().do_GET()
        body=(dist/'index.html').read_text('utf8').replace('<head>','<head>'+probe).encode()
        self.send_response(200)
        self.send_header('Content-Type','text/html; charset=utf-8')
        self.send_header('Content-Length',str(len(body)));self.end_headers();self.wfile.write(body)

with http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler) as s, tempfile.TemporaryDirectory(dir=root/'.tools/tmp',ignore_cleanup_errors=True) as tmp:
    threading.Thread(target=s.serve_forever,daemon=True).start()
    edge=Path(os.environ['ProgramFiles(x86)'])/'Microsoft/Edge/Application/msedge.exe'
    out=root/'preview-v0.2.3-Xmas.png'
    subprocess.run([str(edge),'--headless=new','--disable-background-networking','--disable-extensions',
        '--no-first-run','--disable-gpu','--disable-sync','--user-data-dir='+tmp,'--window-size=1340,928',
        '--virtual-time-budget=5000','--screenshot='+str(out),f'http://127.0.0.1:{s.server_port}/'],
        timeout=25,check=True,stderr=subprocess.DEVNULL)
    s.shutdown()
    print(proof,out)
    assert proof==['/proof/10-pages-ok'] and out.exists()

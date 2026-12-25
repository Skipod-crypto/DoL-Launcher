"""Exercise the built UI using a temporary Edge profile and synthetic IPC only."""
from pathlib import Path
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
import subprocess
import tempfile
import threading

DESKTOP = Path(__file__).resolve().parents[1]
PHONE = (DESKTOP.parent / 'android/AndroidManifest.xml').exists()
EDGE = Path(os.environ['ProgramFiles(x86)']) / 'Microsoft/Edge/Application/msedge.exe'
UI = DESKTOP / 'ui/dist'
PROBE = r"""<script>
const phone = PHONE, delay = ms => new Promise(r=>setTimeout(r,ms))
let states=0, summaries=0, scans=0, launches=0, picked=false, imported=false, online=false
if (phone) delete HTMLElement.prototype.inert
Object.defineProperty(navigator,'clipboard',{value:{writeText:async()=>{throw Error('denied')}}})
localStorage.setItem('dol-health-v1','do-not-include')
function reply(op,body) {
  switch (op) {
    case 'window':return false
    case 'policyCheck':return online?{verified:true,blocked:false,mods:true,beauty:true,serial:1,expires:Math.ceil(Date.now()/1000)+3600}:{verified:false}
     case 'market':return {items:[{label:'枯木逢春',kind:'功能模组',...(online?{token:'fixture',hint:'需要枫桦框架'}:{reason:'本地索引'})},{label:'美化包',kind:'美化包',reason:'本地索引'}],warnings:[]}
     case 'pick':picked=body.kind==='mod';return 'demo.modpack'
     case 'mod':imported=body.action==='install'&&body.path==='demo.modpack';return {mid:'fixture'}
    case 'state':
      if (++states===1) return new Promise(()=>{})
      return {versions:[{id:'fixture',name:'do-not-include',path:'do-not-include',source:'lyra',exists:true}],settings:{window_size:'1280,800'}}
    case 'launch': launches++;return {}
    case 'mods':
      if(body.summary) summaries++; else scans++
      return {items:[{id:'mod',name:'test',enabled:true,warnings:[]}],embedded:[],warnings:[]}
    case 'backups':return []
    case 'network_get':return {mode:'auto',limit:4,mirrors:[]}
    case 'diagnostics':return 'Android API 36 / WebView test\ngame-renderer-killed'
    default:throw Error(op)
  }
}
if(phone) window.AndroidLauncher={postMessage(message){
  const {id,op,body}=JSON.parse(message)
  Promise.resolve(reply(op,body)).then(data=>window.__androidReply(id,{ok:true,data}))
}}
else window.__TAURI__={core:{invoke:async(cmd,{op,body})=>reply(op,body)}}
addEventListener('load',async()=>{
  const check=(ok,step)=>{if(!ok)throw Error(step)}
  const button=label=>[...document.querySelectorAll('button')].find(b=>b.innerText.trim()===label)
  async function click(b){
    check(b && !b.disabled && !b.closest('[inert]') && getComputedStyle(b).pointerEvents!=='none','blocked')
    b.click();await delay(80)
  }
  try {
    await delay(120)
    check(!document.querySelector('[inert],.working'),'startup locked')
    await delay(15100)
    check(document.querySelector('.alert')?.textContent.includes('超时'),'timeout')
    await click(document.querySelector('[aria-label="刷新"]'))
    check(summaries===1 && !scans,'home scan')
    const toggle=document.querySelector('.theme-toggle')
    check(toggle?.getAttribute('aria-pressed')==='false','classic theme')
    await click(toggle)
    check(document.querySelector('.shell.christmas') && localStorage.getItem('dol.launcher.theme')==='christmas','christmas theme')
    const hero=document.querySelector('.hero')
    check(getComputedStyle(hero,'::before').backgroundImage.includes('data:image/svg+xml'),'offline scene')
    check(hero.scrollWidth<=hero.clientWidth+1,'hero overflow')
    await click(document.querySelector('.hero .primary'))
    check(launches===1 && !scans && summaries===1 && !document.querySelector('[inert],.working'),'launch scan')
    await click(document.querySelector('.stats .mint'))
    check(scans===1 && document.querySelector('article.mod'),'full scan')
    if(phone)await click(button('更多'))
    await click(button('模组市场'))
     check(document.querySelectorAll('.index-note').length===2&&!button('一键下载'),'offline index')
     online=true
     await click(button('重新检查'))
     check(button('一键下载')&&!button('一键下载').disabled && document.body.innerText.includes('需要枫桦框架'),'market recovery')
     if(phone)await click(button('更多'))
     await click(button('美化中心'))
     check(document.querySelectorAll('.resource').length===1,'beauty filter')
     await click(document.querySelector('.local-import summary'))
     await click(button(phone?'选择文件':'浏览'))
     await click(button('导入'))
     check(picked&&imported&&document.querySelector('article.mod'),'local beauty import')
     if(phone)await click(button('更多'))
     await click(button('设置'))
    check(document.querySelector('.themes button:last-child')?.getAttribute('aria-pressed')==='true','selected theme')
    await click(button('经典星夜'))
    check(!document.querySelector('.christmas') && localStorage.getItem('dol.launcher.theme')==='classic','restore classic')
    await click(button('复制诊断信息'))
    const text=document.querySelector('textarea[aria-label="诊断信息"]').value
    check(text.includes('state-timeout') && text.includes('launch-open') && !text.includes('do-not-include'),'report')
    check(!phone||text.includes('game-renderer-killed'),'renderer')
    check(document.querySelector('main').scrollWidth<=document.querySelector('main').clientWidth+1,'overflow')
    await fetch('/result/pass')
  } catch(e) { await fetch('/result/'+encodeURIComponent(String(e).slice(0,80))) }
})
</script>"""

results=[]
class Handler(SimpleHTTPRequestHandler):
    def __init__(self,*args,**kw):
        super().__init__(*args,directory=str(UI),**kw)
    def log_message(self,*args):
        pass
    def do_GET(self):
        if self.path == '/' and os.environ.get('DOL_TEST_WEBVIEW_HOST'):
            body = '<iframe src="/app" width="{}" height="860"></iframe>'.format(390 if PHONE else 1280)
            body += '<script>setInterval(async()=>{if((await fetch("/done")).status===204)location="/exit"},150)</script>'
            self.send_response(200)
            self.send_header('Content-Type','text/html; charset=utf-8')
            self.end_headers()
            self.wfile.write(body.encode())
            return
        if self.path == '/done':
            self.send_response(204 if results else 200)
            self.end_headers()
            return
        if self.path.startswith('/result/'):
            results.append(self.path[8:])
            self.send_response(204)
            self.end_headers()
            return
        if self.path not in ('/','/app'):
            return super().do_GET()
        if self.path=='/':
            body=f'<iframe src="/app" width="{390 if PHONE else 1280}" height="860"></iframe>'
        else:
            script=PROBE.replace('PHONE',str(PHONE).lower())
            body=(UI/'index.html').read_text(encoding='utf8').replace('<head>','<head>'+script)
        data=body.encode()
        self.send_response(200)
        self.send_header('Content-Type','text/html; charset=utf-8')
        self.send_header('Content-Length',str(len(data)))
        self.end_headers()
        self.wfile.write(data)

if __name__=='__main__':
    with ThreadingHTTPServer(('127.0.0.1',0),Handler) as server, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        # Optional hidden WebView2 harness opens the loopback port with a fresh profile
        # and exits on /exit. Edge is the standalone default.
        host = os.environ.get('DOL_TEST_WEBVIEW_HOST')
        if host:
            subprocess.run([host,str(server.server_port),tmp],timeout=45,check=True)
        else:
            subprocess.run([str(EDGE),'--headless=new','--disable-background-networking','--disable-extensions',
                '--no-first-run','--disable-sync','--disable-gpu','--user-data-dir='+tmp,'--window-size=1340,940',
                '--virtual-time-budget=20000','--dump-dom',f'http://127.0.0.1:{server.server_port}/'],
                stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=45,check=True)
        server.shutdown()
        assert results==['pass'],results
        print('Android' if PHONE else 'Windows','startup, timeout, theme, launch, mods, offline market, recovery, import, diagnostics passed')

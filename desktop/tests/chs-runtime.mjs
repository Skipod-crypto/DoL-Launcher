// Test-only Edge instance with an ephemeral profile and private DevTools pipe.
import {spawn} from 'node:child_process'
import {setTimeout as delay} from 'node:timers/promises'
import assert from 'node:assert/strict'
const [url,profile]=process.argv.slice(2)
assert.match(url,/^http:\/\/127\.0\.0\.1:\d+\/$/)
const proc=spawn(process.env.DOL_TEST_EDGE_EXE,['--headless=new','--no-first-run','--disable-sync','--disable-background-networking','--disable-extensions','--disable-gpu','--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1',`--user-data-dir=${profile}`,'--remote-debugging-port=0','about:blank'],{stdio:['ignore','ignore','pipe']})
const watchdog=setTimeout(()=>{proc.kill();process.exit(2)},65000)
let endpoint='',log='',ws,seq=0,events=[],pending=new Map()
proc.stderr.setEncoding('utf8');proc.stderr.on('data',s=>{log+=s;endpoint=log.match(/DevTools listening on (ws:\/\/127\.0\.0\.1:\d+\/devtools\/browser\/[\w-]+)/)?.[1]||''})
function request(method,params={},sessionId){return new Promise((resolve,reject)=>{const id=++seq;pending.set(id,{resolve,reject});ws.send(JSON.stringify({method,params,sessionId,id}))})}
try {
  for(let i=0;i<100&&!endpoint&&proc.exitCode===null;i++)await delay(100)
  assert(endpoint,log.slice(-400))
  ws=new WebSocket(endpoint)
  await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject})
  ws.onmessage=({data})=>{const msg=JSON.parse(data);const job=pending.get(msg.id);if(job){pending.delete(msg.id);if(msg.error)job.reject(Error(msg.error.message));else job.resolve(msg.result)}else if(msg.method==='Runtime.exceptionThrown')events.push(msg.params.exceptionDetails.exception?.description?.slice(0,140))}
  const {targetId}=await request('Target.createTarget',{url:'about:blank'})
  const {sessionId}=await request('Target.attachToTarget',{targetId,flatten:true})
  await request('Runtime.enable',{},sessionId)
  await request('Page.navigate',{url},sessionId)
  let result={}
  for(let n=0;n<90;n++){
    await delay(500)
    const response=await request('Runtime.evaluate',{expression:`({text:(document.querySelector('#passages')?.innerText||document.body?.innerText||'').slice(0,380),files:performance.getEntriesByType('resource').filter(x=>x.name.includes('/mods/')||x.name.endsWith('modList.json')).map(x=>[new URL(x.name).pathname,x.decodedBodySize])})`,returnByValue:true},sessionId)
    result=response.result.value||{}
    if(/角色创建|创建角色|开始游戏|自定义|选择你的设置|选择设置/.test(result.text))break
  }
  console.log('game start:',JSON.stringify(result),'errors:',events.slice(0,3))
  assert.match(result.text,/角色创建|创建角色|开始游戏|自定义|选择你的设置|选择设置/)
  assert.equal(result.files.filter(x=>x[0].startsWith('/mods/')&&x[1]>0).length,2)
}finally{
  if(ws?.readyState===1){ws.send(JSON.stringify({id:++seq,method:'Browser.close'}));await delay(800);ws.close()}
  if(proc.exitCode===null)proc.kill();clearTimeout(watchdog)
}

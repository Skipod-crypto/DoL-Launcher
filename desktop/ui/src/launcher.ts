import { record, timeoutFor, timedOut } from './health'
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'

export interface Game {
  id: string; name: string; game_version: string; path: string; exists: boolean
  has_modloader: boolean; port: number; source?: string; tag?: string; last_played?: string
}
interface State {versions: Game[]; last_opened?: string; backup_dir?: string; settings: {window_size: string}}
export interface Mod {conflicts?:string[]; id: string; name: string; version: string; file: string; beauty: boolean; enabled: boolean; warnings: string[]}
interface ModList {items: Mod[]; embedded: Mod[]; warnings: string[]}
export interface Asset {label: string; name: string; size: number; token: string; is_apk?: boolean; apk_size?: number}
interface Release {catalog_source?: string; tag: string; published: string; assets: Asset[]}
export interface Resource {
  label: string; kind: string; hint?: string; file?: string; alias?: string; game?: string; author?: string; date?: string
  token?: string; size?: number; repo: string; link?: string; reason?: string; mid?: string; enabled?: boolean; sha256?: string; key?: string
}
interface Market {items: Resource[]; warnings: string[]; revision?: number; wikiCount?: number}
export interface Backup {name: string; key: string; kind: string; created: string; count: number; size: number; sha256: string}
interface Progress {route?: string; status: string; id?: string; done?: number; total?: number; speed?: number; percent?: number; message?: string; error?: string}
type Body = Record<string, unknown>
interface Job extends Progress {task: string; label: string; target: string; op: string; body: Body; uncertain?: boolean}
export type Page = 'home'|'library'|'install'|'market'|'beauty'|'mods'|'saves'|'tasks'|'settings'|'studio'
type PathField = 'scan'|'zip'|'mod'|'save'
type Core = { __TAURI__?: { core: { invoke: <T>(cmd: string, data: Body) => Promise<T> } } }
type Reply = {ok:true; data:unknown} | {ok:false; error:string}
declare global {
  interface Window {
    AndroidLauncher?: {postMessage(message:string):void}
    __androidReply?: (id:number, envelope:Reply)=>void
  }
}
const bridge = window.AndroidLauncher
export const android = !!bridge
const replies = new Map<number, (reply:Reply)=>void>()
// Avoid reusing outstanding IDs after reloading the WebView document.
let requestId = Math.floor(Math.random() * 1_000_000_000)
if (bridge) {
  document.documentElement.classList.add('android')
  window.__androidReply = (id, envelope) => {
    const receive = replies.get(id)
    replies.delete(id)
    receive?.(envelope)
  }
}
export function api<T = unknown>(op: string, body: Body = {}): Promise<T> {
  if (bridge) return new Promise<T>((resolve, reject) => {
    const id = ++requestId
    const ms = op === 'policyCheck' ? 25000 : op === 'diagnostics' ? 3000 : timeoutFor(op)
    const limit = ms ? window.setTimeout(() => {
      if (replies.delete(id)) reject(timedOut(op))
    }, ms) : undefined
    replies.set(id, reply => {
      clearTimeout(limit)
      if (reply?.ok === true) resolve(reply.data as T)
      else reject(reply?.error || 'Android 服务未返回有效结果')
    })
    try {
      const message = JSON.stringify({id, op, body})
      if (message.length > 1024 * 1024) throw Error('请求过大，请缩小资源后再试')
      bridge.postMessage(message)
    }
    catch (error) { clearTimeout(limit); replies.delete(id); reject(error) }
  })
  const core = (window as unknown as Core).__TAURI__?.core
  if (!core) return Promise.reject('未连接桌面服务，请从启动器打开。')
  return core.invoke<T>('request', {op, body})
}
export function fileName(path:string) {
  const last = path.split('/').pop() || ''
  try { return decodeURIComponent(last).split('/').pop() || last } catch { return last }
}
export function bytes(n?: number) {
  if (!n) return '0 B'
  const i = Math.min(3, Math.max(0, Math.floor(Math.log(n) / Math.log(1024))))
  return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${['B','KB','MB','GB'][i]}`
}
export const visual = (r: Resource) => ['美化包','基础图片','美化工具','外观与界面'].includes(r.kind)
const emptyMods = (): ModList => ({items: [], embedded: [], warnings: []})
const emptyMarket = (): Market => ({items: [], warnings: []})
const closed = (j: Job) => ['complete','failed'].includes(j.status)

export function useLauncher() {
  const state = ref<State>({versions: [], settings: {window_size:'1440,900'}})
  const selected = ref(''), page = ref<Page>('home')
  const current = computed(() => state.value.versions.find(g => g.id === selected.value))
  const mods = ref<ModList>(emptyMods()), market = ref<Market>(emptyMarket()), backups = ref<Backup[]>([])
  const paths = reactive({scan:'D:\\', zip:'', mod:'', save:''})
  const found = ref<{path:string; name:string}[]>([]), scanned = ref(false)
  const source = ref('lyra'), releases = ref<Release[]>([]), fetched = ref(false)
  const jobs = ref<Job[]>([]), active = computed(() => jobs.value.filter(j => !closed(j)).length)
  const busy = ref(false), loading = ref(false), error = ref(''), toast = ref(''), windowSize = ref('')
  const question = ref<{title:string; text:string; action:()=>Promise<void>} | null>(null)
  let timer = 0, ticket = 0, stateTicket = 0, alive = true
  function notify(text: string) {
    toast.value = text
    clearTimeout(timer)
    timer = window.setTimeout(() => toast.value = '', 4700)
  }
  async function run(fn: () => Promise<unknown>) {
    if (busy.value) return
    busy.value = true; error.value = ''
    try { await fn() } catch (e) { error.value = String(e) } finally { busy.value = false }
  }
  async function synchronize(prefer = '') {
    const n = ++stateTicket, next = await api<State>('state').catch(e => {record('state-error'); throw e})
    if (stateTicket !== n) return
    state.value = next
    selected.value = [prefer, selected.value, next.last_opened, next.versions[0]?.id].find(id => next.versions.some(g => g.id === id)) || ''
    if (!android && !windowSize.value) windowSize.value = next.settings.window_size
  }
  async function load(refresh = false) {
    const n = ++ticket, id = selected.value, p = page.value
    loading.value = true
    const queries: Promise<void>[] = []
    if (id && (p==='mods' || p==='home')) {
      // Only CHS needs embedded dependency names for its repair prompt on home.
      const summary = p === 'home' && current.value?.source !== 'chs'
      if (p === 'mods') mods.value = emptyMods()
      queries.push(api<ModList>('mods',{id,summary}).then(v => {
        if (n===ticket && selected.value===id) mods.value=v
      }))
    }
    if (['market','beauty'].includes(p)) {
       queries.push(api<Market>('market',{id,refresh}).then(v => {
         if (n===ticket && selected.value===id) market.value=v
       }))
     }
    if (['saves','home'].includes(p)) queries.push(api<Backup[]>('backups').then(v => {if (n===ticket) backups.value=v}))
    const results = await Promise.allSettled(queries)
    if (n !== ticket) return
    loading.value = false
    const failures = results.flatMap(r => r.status === 'rejected' ? [String(r.reason)] : [])
    if (failures.length) error.value = failures.join(' · ')
  }
  watch(selected, () => { mods.value = emptyMods(); market.value = emptyMarket(); paths.mod = '' }, {flush:'sync'})
  watch(source, () => {releases.value=[]; fetched.value=false})
  watch(() => paths.scan, () => {found.value=[]; scanned.value=false})
  function go(p: Page, id = '') {
    error.value=''; page.value=p
    if (id) selected.value=id
    document.querySelector('main')?.scrollTo(0,0)
    void load()
  }
  async function reload() {
    const pageAtStart = page.value
    try {
      error.value = ''
      await synchronize()
      if (page.value === pageAtStart || current.value) void load()
    } catch (e) { error.value = String(e) }
  }
  onMounted(async()=>{
    await reload()
    if(android&&!error.value&&!current.value&&page.value==='home') go('install')
  })
  type Access = 'beauty'|'games'|'mods'|'repair'|'apk'
  interface Policy extends Record<Access,boolean> {
    announcement?:string; maintenance?:boolean; master?:boolean; serial?:number;
    verified:boolean; message:string; update:boolean; latest:string; minimum:string; blocked:boolean; expires:number
  }
  const policy = ref<Policy>(), checking = ref(false), expired = ref(false)
  let deadline = 0, timeout = 0
  function safeText(value:unknown, fallback:string) {
    const text = String(value ?? '')
    return !text || /(?:https?:|www\.|github|miraheze|gitlab|wiki|镜像|加速域名|作者页|手动下载|自行下载|前往下载)/i.test(text) ? fallback : text
  }
  function fresh(p:Policy) {
    return !expired.value && Number.isSafeInteger(p.expires) && p.expires > Date.now()/1000
  }
  // Never rely solely on a reactive timer: a suspended WebView can resume after expiry.
  function allowed(key:Access) {
    const p = policy.value
    return !checking.value && p?.verified === true && p.blocked === false && p[key] === true && fresh(p)
  }
  function canCatalog() {return allowed('games') || (android && allowed('apk'))}
  function canStart(op:string, body:Body) {
    if (op==='install') return 'token' in body ? allowed('games') : typeof body.path==='string' && !!body.path
    if (op==='downloadMod') return allowed('mods')||allowed('beauty')
    if (op==='repairChs') return allowed('repair')
    if (op==='downloadApk') return android && allowed('apk')
    return false
  }
  function requireAccess(ok:boolean) {
    if (!ok) throw Error('此项在线功能暂不可用，请重新检查下载权限。')
  }
  const policyStatus = computed(()=>{
    const p = policy.value
    if (checking.value) return '正在检查在线下载权限…'
    if (p?.verified!==true) return '未能验证下载权限，在线功能已关闭'
    if (!fresh(p)) return '下载权限已过期，请重新检查'
    if(p.maintenance) return '在线下载维护中'
    if(p.master===false) return '在线下载已暂停'
    if (p.blocked!==false) return '当前版本已暂停在线下载'
    const items = [allowed('games') && '游戏', allowed('mods') && '模组', allowed('beauty') && '美化', allowed('repair') && '中文组件', android && allowed('apk') && '独立 APK'].filter(Boolean)
    return items.length ? `可下载：${items.join('、')}` : '在线下载已暂停'
  })
  function scheduleExpiry() {
    clearTimeout(deadline)
    const p = policy.value
    if (p?.verified!==true || !alive) return
    if (!fresh(p)) { expired.value=true; return }
    deadline=window.setTimeout(scheduleExpiry,Math.min(2147483647,Math.max(1,Math.ceil(p.expires*1000-Date.now()))))
  }
  let periodic=0, lastCheck=0
  function periodicCheck(){scheduleExpiry(); if(!document.hidden && Date.now()-lastCheck>=295000 && !busy.value)void checkPolicy()}
  async function checkPolicy() {
    if (checking.value || !alive) return
    const old=policy.value;lastCheck=Date.now();checking.value=true; policy.value=undefined; expired.value=false
    clearTimeout(deadline)

    try {
      const p=await Promise.race([
        api<Policy>('policyCheck',{}),
        new Promise<never>((_,reject)=>{timeout=window.setTimeout(()=>reject(Error('检查超时')),25000)})
      ])
      if (alive && p?.verified===true && typeof p.blocked==='boolean' && Number.isSafeInteger(p.expires)) {
        policy.value=p
        scheduleExpiry()
      }
    } catch { policy.value=undefined }
    finally { clearTimeout(timeout); checking.value=false; if(!policy.value || policy.value.blocked || old?.serial!==policy.value.serial){releases.value=[];fetched.value=false;market.value=emptyMarket()} }
    if (alive && ['market','beauty'].includes(page.value)) void load()
  }
  onMounted(()=>{
    periodic=window.setInterval(periodicCheck,300000);document.addEventListener('visibilitychange',periodicCheck)
    void checkPolicy()
  })
  onUnmounted(()=>{
    alive=false; clearTimeout(timer); clearTimeout(timeout); clearTimeout(deadline)
    clearInterval(periodic);document.removeEventListener('visibilitychange',periodicCheck)
  })
  function ask(title:string, text:string, action:()=>Promise<void>) {question.value={title,text,action}}
  function accept() {const fn=question.value?.action; question.value=null; if (fn) void run(fn)}
  function launch(id:string) {
    return run(async () => {
      record('launch-request')
      try { await api('launch',{id}) }
      catch (e) { record('launch-error'); throw e }
      record('launch-open')
      notify('已发送启动请求')
      // Do not start another mod scan while the game is parsing its HTML.
      await synchronize(id)
    })
  }
  function forget(g:Game) {
    ask('从游戏库移除？',android?`移除「${g.name}」后将无法从游戏库启动此版本。请先导出重要存档。`:`仅移除「${g.name}」的登记，不删除游戏文件。`,async () => {
      await api('forget',{id:g.id}); await synchronize(); go('library')
    })
  }
  function rename(id:string,name:string) {
    return run(async () => {await api('rename',{id,name:name.trim()}); await synchronize(); notify('版本名称已保存')})
  }
  function browse(field:PathField) {
    if (android && field==='scan') return
    return run(async () => {
      if (android) paths[field]=''
      const kind=android&&field==='zip'?'game':field==='scan'?'folder':field==='save'?'save':field==='mod'?'mod':'zip'
      const result=await api<{path:string}|string>('pick',{kind})
      const path=typeof result==='string'?result:result?.path
      if (path) paths[field]=path
    })
  }
  function scan() { return run(async()=>{found.value=[];scanned.value=false;found.value=await api('scan',{path:paths.scan});scanned.value=true}) }
  function register(pathsToAdd:string[]) {
    const add=async()=>{
      let id=''
      try {
        for (const path of pathsToAdd) {
          const g=await api<Game>('register',{path}); id=g.id
          found.value=found.value.filter(item=>item.path!==path)
        }
      } finally {await synchronize(id)}
      notify(`已加入 ${pathsToAdd.length} 个版本`); go('library')
    }
    if (pathsToAdd.length>1) ask('批量加入游戏库',`登记 ${pathsToAdd.length} 个目录，不移动原游戏。`,add)
    else void run(add)
  }
  function catalog() {return run(async()=>{
    requireAccess(canCatalog())
    releases.value=[]; fetched.value=false
    const before=policy.value, previousSource=source.value, next=await api<Release[]>('catalog',{source:source.value})
    if (before?.serial===policy.value?.serial && previousSource===source.value && canCatalog()) {releases.value=next; fetched.value=true}
  })}
  function refreshMarket() {if(!loading.value) return load(true)}
  const pending = (token:string) => jobs.value.some(j=>!closed(j)&&j.body.token===token&&(!j.body.id||j.body.id===selected.value))
  async function monitor(j:Job) {
    j.uncertain=false
    while (alive && !closed(j)) {
      try {Object.assign(j,await api<Progress>('task',{task:j.task}))}
      catch(e) {j.uncertain=true; error.value=`无法查询下载状态，请在下载管理重新查询：${e}`; return}
      if (!closed(j)) await new Promise(resolve=>setTimeout(resolve,550))
    }
    if (!alive) return
    if (j.status==='failed') {error.value=`${j.label}：${j.error || (j.op==='downloadApk'?'下载失败':'安装失败')}`;return}
    if (j.op==='downloadApk') {
      notify('APK 已下载，请在「下载管理」点「打开安装器」并在系统中确认。')
      return
    }
    notify(j.op==='repairChs'?'已启用中文汉化和原版图片，请重新启动游戏。':j.op==='install'?`${j.label} 已加入游戏库`:`${j.label} 已导入，需在模组管理启用`)
    try {
      if (j.op==='install') await synchronize()
      if (!j.body.id || j.body.id===selected.value) await load()
    } catch(e) {error.value=`安装已完成，刷新失败：${e}`}
  }
  // Both run and ask execute the callback under the same busy lock.
  function enqueue(op:string,body:Body,label:string,target:string) {
    return async()=>{
      requireAccess(canStart(op,body))
      const {task}=await api<{task:string}>(op,body)
      const job=reactive<Job>({op,body,label,target,task,status:'starting'})
      if(op==='downloadApk') go('tasks')
      jobs.value.unshift(job); notify(`已添加下载任务 · ${label}`); void monitor(job)
    }
  }
  function install(a?:Asset) {return run(enqueue('install',a?{token:a.token}:{path:paths.zip},a?.name||(android?fileName(paths.zip):paths.zip),'游戏库'))}
  function downloadApk(a:Asset) {
    if(!android||!allowed('apk')||!a.is_apk||!a.token||pending(a.token)) return
    ask('下载并独立安装？',`仅下载原版 APK「${a.name}」，不含另附的汉化、图片等配套组件。同包名应用可能被覆盖，请先备份。独立应用与启动器不共享存档。下载后需在系统安装器中确认。`,
      enqueue('downloadApk',{token:a.token},a.name,'独立安装'))
  }
  function openInstaller(j:Job) {
    if(!android||!allowed('apk')||j.op!=='downloadApk'||j.status!=='complete') return
    return run(()=>api('openInstaller',{task:j.task}))
  }
  function repairChs() {
    const game=current.value
    if (!allowed('repair') || !game || game.source!=='chs') return
    ask('补齐并启用中文组件？',`目标：${game.name}${android?'':`（端口 ${game.port}）`}。校验并补齐同版 ModI18N 与原版图片包，按此顺序置于外部模组列表开头。请先关闭游戏。不会重新安装游戏或迁移存档。`,async()=>{
      requireAccess(allowed('repair'))
      const body={id:game.id}
      const {task}=await api<{task:string}>('repairChs',{...body})
      const job=reactive<Job>({op:'repairChs',body,label:'补齐中文组件',target:game.name,task,status:'starting'})
      jobs.value.unshift(job); notify('正在补齐中文组件，进度见下载管理'); void monitor(job)
    })
  }
  function download(a:Resource) {if(current.value&&a.token)return run(enqueue('downloadMod',{id:selected.value,token:a.token},a.label,current.value.name))}
  function retry(j:Job) {if(j.status==='failed')return run(enqueue(j.op,j.body,j.label,j.target))}
  function change(action:string, mid='',order?:string[]) {
    const id=selected.value
    const update=async()=>{
      const data=action==='install'?{path:paths.mod}:action==='order'?{order}:{mid}
      await api('mod',{id,action,...data}); if(action==='install') paths.mod=''
      if(action==='install' && page.value==='beauty') go('mods')
       else await load()
       notify(action==='install'?'已导入，请在模组管理中核对前置与启用状态':'模组清单已更新，请重新启动游戏')
    }
    if(action==='remove') ask('移除模组？','停用并隐藏此模组，保留原始文件。',update)
    else void run(update)
  }
  function backup() {
    const id=selected.value
    ask('创建存档快照',`请先关闭游戏「${current.value?.name}」，避免同时写入存档。`,async()=>{
      await api('backup',{id});await load(); notify('快照已创建')
    })
  }
  function restore(b:Backup) {
    const id=selected.value
    ask('覆盖当前版本的全部槽位？',`将「${b.name}」恢复到「${current.value?.name}」。请先关闭游戏并备份目标版本。恢复不会合并槽位，跨版本及不同模组可能不兼容。`,async()=>{
      await api('restore',{id,key:b.key});await load();notify('恢复完成，请重新启动游戏核对存档')
    })
  }
  function exportSave(key:string) {return run(()=>api('exportSave',{key}))}
  function archive() {return run(async()=>{await api('importSave',{path:paths.save});paths.save='';await load();notify('文件已归档，未改动游戏槽位')})}
  function settings() {return run(async()=>{
    if (!/^\d{3,4},\d{3,4}$/.test(windowSize.value)) throw Error('请输入宽度和高度，例如 1440,900')
    await api('settings',{window_size:windowSize.value});await synchronize();notify('窗口设置已保存')
  })}
  return reactive({state,selected,page,current,mods,market,backups,paths,found,scanned,source,releases,fetched,jobs,active,busy,loading,error,toast,windowSize,question,
    go,reload,accept,launch,forget,rename,browse,scan,register,catalog,policy,policyStatus,checking,expired,checkPolicy,allowed,canCatalog,canStart,safeText,refreshMarket,pending,monitor,install,downloadApk,openInstaller,download,retry,change,backup,restore,exportSave,archive,settings,repairChs})
}

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { MoonStar, House, Library, CloudDownload, ShoppingBag, Palette, Boxes, Database, ArrowDownToLine, Settings, Play, Plus, Search, FolderOpen, ArrowRight, ChevronRight, ChevronDown, RefreshCw, Layers, HardDrive, X, Check, CircleAlert, Archive, GripVertical, ArrowUp, ArrowDown, Trash2, FileUp, FileDown, RotateCcw, Pencil, Package, Clock3, Image, ShieldCheck, Download, LoaderCircle } from 'lucide-vue-next'
import {android,fileName,useLauncher,visual,bytes,type Page,type Mod,type Resource} from './launcher'
import NetworkSettings from './NetworkSettings.vue'
import Health from './Health.vue'
import Studio from './Studio.vue'
import { Paintbrush, Snowflake, TreePine } from 'lucide-vue-next'
const l=useLauncher()
const themeKey='dol.launcher.theme'
const christmas=ref(false)
const sessionOnly=ref(false)
try { christmas.value=localStorage.getItem(themeKey)==='christmas' }
catch { sessionOnly.value=true }

function setTheme(enabled:boolean) {
  christmas.value=enabled
  try {
    localStorage.setItem(themeKey,enabled?'christmas':'classic')
    sessionOnly.value=false
  } catch { sessionOnly.value=true }
}
async function copyRepo(repo:string){
  if(!/^[a-z0-9-]+\/[a-z0-9_.-]+$/i.test(repo))return
  try{await navigator.clipboard.writeText('https://github.com/'+repo);l.toast='已复制作者仓库地址';window.setTimeout(()=>{if(l.toast==='已复制作者仓库地址')l.toast=''},2200)}catch{l.error='复制失败，可手动选择仓库名'}
}
const conflictCount=computed(()=>[...l.mods.items,...l.mods.embedded].filter(m=>m.conflicts?.length).length)
const nav = [
  ['home','首页',House],['library','游戏库',Library],['install','添加游戏',CloudDownload],
  ['market','模组市场',ShoppingBag],['beauty','美化中心',Palette],['mods','模组管理',Boxes],['saves','存档管理',Database],
  ['tasks','下载管理',ArrowDownToLine],['settings','设置',Settings],['studio','像素画板',Paintbrush]
] as const
const title=computed(()=>nav.find(n=>n[0]===l.page)?.[1])
const more=ref(false)
const dock=[nav[0],nav[1],nav[5],nav[6]]
const extras=[nav[2],nav[3],nav[4],nav[9],nav[7],nav[8]]
const installModes=android?[['online','在线下载'],['zip','本地导入']]:[['scan','本机扫描'],['online','在线下载'],['zip','本地 ZIP']]
const stem=(name:string)=>name.replace(/\.(apk|zip)$/i,'').toLowerCase()
const releases=computed(()=>l.releases.map(r=>{
  const apks=new Set(r.assets.filter(a=>android&&a.is_apk).map(a=>stem(a.name)))
  const backup=r.assets.filter(a=>!a.is_apk&&/\.zip$/i.test(a.name)&&apks.has(stem(a.name)))
  return {...r,assets:r.assets.filter(a=>!backup.includes(a)),backup}
}))
const storageWarning='卸载应用或清除数据会删除本机游戏、存档和应用内备份。请先将重要存档导出到应用外，并核对文件。'
const targetPages: Page[]=['mods','studio']
const sourceNames:Record<string,string>={lyra:'Lyra 整合包',chs:'汉化组构建',vanilla:'英文原版 + ModLoader',external:'本地游戏',local:'本地安装'}
const labels:Record<string,string>={starting:'等待中',connecting:'连接中',downloading:'下载中',done:'等待校验',verifying:'校验中',extracting:'解压中',registering:'登记中',failed:'失败',complete:'已完成'}
const q=ref(''), filter=ref('all'), format=ref('all'), mode=ref(android?'zip':'scan'), editing=ref(''), alias=ref('')
const drag=ref(''),hover=ref('')
watch(()=>[l.page,l.selected],()=>{q.value=''; filter.value='all';format.value='all';editing.value=''; drag.value=''},{flush:'sync'})
function add(v:string){mode.value=android&&v==='scan'?(l.canCatalog()?'online':'zip'):v; l.go('install')}
const enabled=computed(()=>l.mods.items.filter(m=>m.enabled).length)
const missingChs=computed(()=>['ModI18N','GameOriginalImagePack'].filter(name=>!l.mods.items.some(m=>m.name===name&&m.enabled)&&!l.mods.embedded.some(m=>m.name===name)))
const resources=computed(()=>l.market.items.filter(a=>(l.page!=='beauty'||visual(a))).sort((a,b)=>Number(!!b.token)-Number(!!a.token)))
const categories=computed(()=>[...new Set(resources.value.map(a=>a.kind))])
const matches=(...text:unknown[])=>text.join(' ').toLowerCase().includes(q.value.trim().toLowerCase())
const results=computed(()=>resources.value.filter(a=>(format.value==='all'||a.kind===format.value)&&(filter.value==='all'||(filter.value==='direct'?a.token:filter.value==='index'?!a.token:a.mid))&&matches(a.label,a.file,a.author,a.alias,a.kind)))
const filteredMods=computed(()=>l.mods.items.filter(m=>matches(m.name,m.file)&&(filter.value==='all'||(filter.value==='enabled'?m.enabled:filter.value==='warnings'?m.warnings?.length:filter.value==='conflicts'?m.conflicts?.length:m.beauty))))
const sortable=computed(()=>!q.value&&filter.value==='all'&&!l.busy)
function drop(mid:string){
  const ids=l.mods.items.map(m=>m.id), i=ids.indexOf(drag.value),j=ids.indexOf(mid)
  drag.value=hover.value=''
  if(!sortable.value||i<0||j<0||i===j)return
  ids.splice(j,0,...ids.splice(i,1));l.change('order','',ids)
}
function icon(a:Resource){return a.kind==='美化包'?Image:visual(a)?Palette:a.kind==='前置框架'?Layers:Package}
function modTitle(m:Mod){return m.warnings?.join(' · ')||m.file}
function jump():void {if(l.current?.exists)void l.launch(l.current.id);else add('scan')}
</script>

<template>
  <div class="shell" :class="{christmas}" @keydown.esc="l.question=null;more=false">
    <aside v-if="!android" :inert="(l.busy||!!l.question) || undefined">
      <div class="brand"><span class="logo"><TreePine v-if="christmas"/><MoonStar v-else/></span><div>DoL <b>Launcher</b><small>v0.2.3-Xmas</small></div></div>
      <nav>
        <template v-for="([key,label,glyph],i) in nav" :key="key">
          <h5 v-if="i===0||i===3||i===7">{{i===0?'游戏':i===3?'内容与数据':'系统'}}</h5>
          <button :title="label" :class="{active:key===l.page}" :aria-current="key===l.page?'page':undefined" @click="l.go(key)"><component :is="glyph"/><span>{{label}}</span><em v-if="key==='tasks'&&l.active">{{l.active}}</em></button>
        </template>
      </nav>
    </aside>
    <div class="workspace" :inert="(!!l.question||more) || undefined">
      <header :inert="(l.busy) || undefined"><h2>{{title}}</h2>
        <button v-if="l.page==='home'" class="theme-toggle" aria-label="圣诞雪夜主题" :aria-pressed="christmas"
                :title="christmas?'切回经典星夜':'切换到圣诞雪夜'" @click="setTheme(!christmas)">
          <Snowflake aria-hidden="true"/><span>圣诞雪夜</span>
        </button>
        <div class="push"></div>
        <button v-if="l.active&&!android" class="subtle" @click="l.go('tasks')"><LoaderCircle class="spin"/>{{l.active}} 项进行中</button>
        <label v-if="l.current" class="selector"><Layers/><select aria-label="切换当前版本" :value="l.selected" @change="l.go(l.page,($event.target as HTMLSelectElement).value)"><option v-for="g in l.state.versions" :key="g.id" :value="g.id">{{g.name}}</option></select><ChevronDown/></label>
        <button v-else-if="!android" class="secondary" @click="add('scan')"><Plus/>添加版本</button>
        <button class="ghost" aria-label="刷新" title="刷新" @click="l.reload"><RefreshCw :class="{spin:l.loading||l.busy}"/></button>
      </header>
      <div v-if="l.error" class="alert" role="alert"><CircleAlert/>{{l.safeText(l.error,'操作失败，请稍后重试。')}}<button class="ghost" aria-label="关闭" @click="l.error='' "><X/></button></div>
      <main :inert="(l.busy) || undefined"><div class="inner" :key="l.page">
        <section v-if="['home','settings','install','market','beauty','tasks','mods'].includes(l.page)" class="card pad" style="margin-bottom:16px;overflow-wrap:anywhere">
          <div class="actions"><strong class="grow" role="status">{{l.policyStatus}}</strong>
            <button class="secondary" :disabled="l.checking" @click="l.checkPolicy"><RefreshCw :class="{spin:l.checking}"/>重新检查</button>
          </div>
          <template v-if="l.policy && !l.expired">
            <p><strong v-if="l.policy.update===true">启动器有新版本 · </strong>最新版本 {{l.safeText(l.policy.latest,'—')}} · 最低支持版本 {{l.safeText(l.policy.minimum,'—')}}</p>
            <p v-if="l.policy.announcement" style="white-space:pre-wrap;overflow-wrap:anywhere"><strong>公告 · </strong>{{l.policy.announcement}}</p><p v-if="l.policy.message">{{l.safeText(l.policy.message,'以当前分类开关为准。')}}</p>
          </template>
          <p v-if="!l.checking && (!l.policy || l.expired || l.policy.blocked)">本地导入、已有游戏和存档管理仍可使用。</p>
        </section>
        <section v-if="l.page==='settings'" class="card pad appearance">
          <h3>启动器主题</h3>
          <div class="themes" role="group" aria-label="启动器主题">
            <button type="button" :aria-pressed="!christmas" @click="setTheme(false)">
              <span class="theme-sample classic"></span>经典星夜<Check v-if="!christmas" aria-hidden="true"/>
            </button>
            <button type="button" :aria-pressed="christmas" @click="setTheme(true)">
              <span class="theme-sample winter"></span>圣诞雪夜<Check v-if="christmas" aria-hidden="true"/>
            </button>
          </div>
          <p v-if="sessionOnly" class="warning" role="status">无法保存主题，选择仅在本次打开时生效。</p>
        </section>
        <section v-if="(l.page==='home'||l.page==='mods')&&l.current?.source==='chs'&&l.current.exists&&!l.loading&&!l.error&&missingChs.length" class="card row" style="margin-bottom:16px">
          <div class="grow"><strong>汉化组构建<template v-if="!android"> · 端口 {{l.current.port}}</template></strong><p>未启用：{{missingChs.map(n=>n==='ModI18N'?'中文汉化（ModI18N）':'原版图片包').join('、')}}。图片包不包含中文文本。</p></div>
          <button class="primary" :disabled="!l.allowed('repair')||l.jobs.some(j=>j.op==='repairChs'&&j.body.id===l.selected&&!['complete','failed'].includes(j.status))" @click="l.repairChs"><Download/>补齐中文组件</button>
        </section>
          <details v-if="l.current&&(l.page==='mods'||l.page==='beauty')" class="card local-import"><summary>导入模组或美化包</summary>
             <p class="import-help">支持 ZIP、MODPACK 和只含 img/ 目录下 PNG 的美化包。可识别外层文件夹或一个内嵌包，多个模组请解压后分开导入。仅启用可信来源。</p>
             <div class="row"><input v-if="!android" v-model="l.paths.mod" placeholder="ZIP / MODPACK 文件路径"><button @click="l.browse('mod')">{{android?'选择文件':'浏览'}}</button><button :disabled="!l.paths.mod" @click="l.change('install')">导入</button><p v-if="android&&l.paths.mod">{{fileName(l.paths.mod)}}</p></div></details>
        <template v-if="l.page==='home'">
          <section class="hero">
            <div class="eyebrow"><span class="star">✦</span> {{christmas?'圣诞快乐':l.current?'当前版本':'欢迎使用'}} <i/></div>
            <h1>Degrees of Lewdity</h1>
            <div v-if="l.current" class="badges"><strong class="cut">{{l.current.name}}</strong><span>{{l.current.game_version}}</span><span v-if="l.current.has_modloader">ModLoader</span><span v-if="!l.current.exists">路径失效</span></div>
            <p v-else>{{android?'可从本机导入完整的 APK 或 ZIP。':'从本机添加已有游戏，版本与存档独立管理。'}}</p>
            <div class="actions"><button class="primary big" @click="jump"><Play v-if="l.current?.exists" fill="currentColor"/><Plus v-else/>{{l.current?.exists?'启动游戏':android?(l.canCatalog()?'在线下载':'本地导入'):'添加游戏'}}</button><button v-if="l.current||l.canCatalog()" class="glass big" @click="l.current?l.go('library'):add(android?'zip':'online')">{{l.current?'切换版本':android?'本地导入':'在线下载'}}<ChevronRight/></button></div>
          </section>
          <div class="stats">
            <button class="card" @click="l.go('library')"><i><Library/></i><div>本地版本<strong>{{l.state.versions.length}}</strong></div><ChevronRight/></button>
            <button class="card mint" :class="{clash:conflictCount}" @click="l.go('mods')"><span v-if="conflictCount" class="clash-note">冲突 {{conflictCount}}</span><i><Boxes/></i><div>已启用模组<strong>{{l.loading?'–':enabled}} <small>/ {{l.mods.items.length}}</small></strong></div><ChevronRight/></button>
            <button class="card rose" @click="l.go('saves')"><i><Archive/></i><div>全部备份<strong>{{l.loading?'–':l.backups.length}}</strong></div><ChevronRight/></button>
          </div>
          <div class="line"><h3>快捷入口</h3></div>
          <div class="duo">
            <button class="card tile violet" @click="l.go('market')"><div><h3>模组市场</h3><p>浏览可安装的模组</p><ArrowRight/></div><Boxes/></button>
            <button class="card tile rose" @click="l.go('beauty')"><div><h3>美化中心</h3><p>探索模型、界面与图片包</p><ArrowRight/></div><Palette/></button>
          </div>
          <div class="line"><h3>我的版本</h3><button class="link" @click="l.go('library')">全部版本<ArrowRight/></button></div>
          <button v-for="g in l.state.versions.slice(0,3)" :key="g.id" class="card row full" @click="l.go('home',g.id)"><i><HardDrive/></i><div class="grow"><strong>{{g.name}}</strong><p class="cut">{{android?(sourceNames[g.source||'']||'本地版本'):g.path}}</p></div><span v-if="g.id===l.selected" class="tag">当前</span><span v-else>{{g.game_version}}</span><ChevronRight/></button>
          <button v-if="!l.current" class="dashed" @click="add(android?'zip':'scan')"><Plus/>{{android?'导入本地 APK / ZIP':'扫描本机游戏'}}</button>
        </template>
        <template v-else-if="l.page==='library'">
          <div class="line"><h3>本地版本 · {{l.state.versions.length}}</h3><button class="primary" @click="add('scan')"><Plus/>添加游戏</button></div>
          <div class="grid library"><article v-for="g in l.state.versions" :key="g.id" class="card game" :class="{chosen:g.id===l.selected}">
            <div class="cover"><span class="tag">{{sourceNames[g.source||'']||'本地版本'}}</span><span v-if="g.id===l.selected" class="tag"><Check/>当前版本</span><strong>{{g.game_version||'DoL'}}</strong></div>
            <div class="pad">
              <form v-if="editing===g.id" class="actions" @submit.prevent="l.rename(g.id,alias); editing='' "><input v-model="alias" required maxlength="160" aria-label="新名称"><button :disabled="!alias.trim()" aria-label="保存"><Check/></button><button type="button" @click="editing=''" aria-label="取消"><X/></button></form>
              <div v-else class="actions"><h3 class="cut grow" :title="g.name">{{g.name}}</h3><button class="ghost" title="重命名" @click="editing=g.id;alias=g.name"><Pencil/></button><button class="ghost" title="移出游戏库" @click="l.forget(g)"><Trash2/></button></div>
              <p v-if="!android" class="cut" :title="g.path">{{g.path}}</p><p :class="{warning:!g.exists}">{{g.exists?(g.has_modloader?'ModLoader':'未检测到 ModLoader'):'游戏文件缺失'}}<template v-if="!android"> · 端口 {{g.port}}</template></p>
              <div class="actions"><button class="primary grow" :disabled="!g.exists" @click="l.launch(g.id)"><Play/>启动</button><button @click="l.go('home',g.id)">设为当前</button><button title="管理模组" @click="l.go('mods',g.id)"><Boxes/></button></div>
            </div>
          </article></div>
          <button v-if="!l.current" class="dashed" @click="add(android?'zip':'scan')"><FolderOpen/>{{android?'导入本地 APK / ZIP':'还没有版本，添加本机已有的游戏'}}</button>
        </template>
        <template v-else-if="l.page==='install'">
          <div class="pills"><button v-for="[k,t] of installModes" :key="k" :class="{on:mode===k}" @click="mode=k">{{t}}</button></div>
          <section v-if="mode==='scan'" class="card pad"><h3>添加本机游戏</h3><p>选择游戏文件夹或它的上级目录，只登记路径，不移动文件。</p><form class="actions" @submit.prevent="l.scan"><input v-model="l.paths.scan" aria-label="扫描目录" required><button type="button" @click="l.browse('scan')"><FolderOpen/>浏览</button><button class="primary"><Search/>扫描</button></form></section>
          <section v-if="mode==='zip'" class="card pad"><h3>{{android?'导入本地游戏':'从压缩包安装'}}</h3><p>{{android?'选择完整游戏 APK 或 ZIP，仅导入启动器，不会安装独立应用。':'选择完整游戏 ZIP。'}}单独的模组请在模组管理中导入。</p>
            <div class="actions"><input v-if="!android" v-model="l.paths.zip" placeholder="游戏 ZIP 路径">
              <button @click="l.browse('zip')"><FolderOpen/>{{android?'选择 APK / ZIP':'浏览'}}</button>
              <button class="primary" :disabled="!l.paths.zip||(android&&l.jobs.some(j=>j.body.path===l.paths.zip&&!['complete','failed'].includes(j.status)))" @click="l.install()">{{android?'导入启动器':'安装'}}</button>
            </div><p v-if="android&&l.paths.zip">{{fileName(l.paths.zip)}}</p>
          </section>
          <template v-if="mode==='scan'&&l.scanned"><div class="line"><h3>发现 {{l.found.length}} 个未登记版本</h3><button v-if="l.found.length>1" @click="l.register(l.found.map(v=>v.path))">全部添加</button></div><div v-for="v in l.found" :key="v.path" class="row card"><div class="grow"><strong>{{v.name}}</strong><p>{{v.path}}</p></div><button @click="l.register([v.path])"><Plus/>添加</button></div></template>
          <section v-if="mode==='online'&&!l.canCatalog()" class="card pad"><h3>在线目录暂不可用</h3><p>可以导入已有游戏文件，也可以稍后重新检查。</p><button class="primary" @click="add('zip')">本地导入</button></section><template v-if="mode==='online'&&l.canCatalog()"><section class="card pad"><h3>在线发行版</h3>
            <p v-if="android">导入启动器可管理模组和存档。{{l.source==='chs'?'导入时会一并下载并启用同版汉化和原版图片。':''}}独立安装只下载原版 APK，不含另附组件，存档独立。</p>
            <p v-else>{{l.source==='chs'?'汉化组套装将分步下载本体、同版汉化和原版图片，校验后自动启用后两项。只列出组件齐全的版本。':'Lyra 含美化组合；英文原版可自行搭配模组。'}}</p>
            <div class="actions"><select v-model="l.source" aria-label="发行源" class="grow"><option v-for="key in ['lyra','chs','vanilla']" :value="key" :key="key">{{sourceNames[key]}}</option></select><button class="primary" :disabled="!l.canCatalog()" @click="l.catalog">获取版本</button></div></section>
            <details v-for="(r,n) in releases" :key="r.tag" :open="n===0" class="card"><summary>{{r.tag}}　{{r.published?.slice(0,10)}} · {{r.catalog_source}}</summary>
              <div v-for="a in r.assets" :key="a.token" class="row">
                <div class="grow"><strong>{{a.label}}<template v-if="!android"> · {{bytes(a.size)}}</template></strong><p>{{a.name}}</p></div>
                <div v-if="android" class="actions package-actions">
                  <button class="primary" :disabled="!l.allowed('games')||l.pending(a.token)" @click="l.install(a)">导入启动器<small>{{bytes(a.size)}}</small></button>
                  <button v-if="a.is_apk" :disabled="!l.allowed('apk')||l.pending(a.token)" @click="l.downloadApk(a)">独立安装<small>{{bytes(a.apk_size)}}</small></button>
                </div>
                <button v-else :disabled="!l.allowed('games')||l.pending(a.token)" @click="l.install(a)"><Download/>{{l.pending(a.token)?'进行中':'下载安装'}}</button>
              </div>
              <details v-if="r.backup.length" class="zip-backup"><summary>ZIP 版本 · {{r.backup.length}}</summary>
                <div v-for="a in r.backup" :key="a.token" class="row"><div class="grow"><strong>{{a.label}} · {{bytes(a.size)}}</strong><p>{{a.name}}</p></div><button :disabled="!l.allowed('games')||l.pending(a.token)" @click="l.install(a)">导入启动器</button></div>
              </details>
            </details><p v-if="l.fetched&&!l.releases.length">未找到可校验的兼容附件，请检查平台权限、版本或配套组件。</p>
          </template>
        </template>
        <section v-else-if="targetPages.includes(l.page)&&!l.current" class="empty card"><Layers/><h3>请先选择游戏版本</h3><p>模组、下载资源与启用顺序按游戏版本隔离。</p><button class="primary" @click="add('scan')">添加游戏</button></section>
        <template v-else-if="l.page==='market'||l.page==='beauty'">
          <button v-if="l.page==='beauty'&&l.current" class="primary" @click="l.go('studio')"><Paintbrush/>打开像素画板</button>
          <div class="line"><div><h3>{{l.page==='beauty'?'外观与界面':'全部资源'}} · {{resources.length}}</h3><p>{{!l.current?'正在浏览内置索引。添加游戏后可匹配可用附件。':'请核对前置和授权。刷新目录可更新基础源。'}}</p></div><button class="secondary" @click="l.current?l.go('mods'):add('online')"><Boxes/>{{l.current?'管理模组':'添加游戏'}}</button></div>
          <p v-if="!l.checking && (l.page==='beauty'?!l.allowed('beauty'):!(l.allowed('mods')||l.allowed('beauty')))" class="warning">当前仅浏览内置索引。可重新检查下载权限，或导入本地文件。</p>
          <div class="filters"><label class="search"><Search/><input v-model="q" type="search" placeholder="搜索名称、作者、文件名"></label><select v-model="format" aria-label="分类"><option value="all">全部分类</option><option v-for="k in categories" :key="k">{{k}}</option></select><select v-model="filter" aria-label="获取方式"><option value="all">全部方式</option><option value="direct">可直装</option><option value="index">仅索引</option><option value="owned">已下载</option></select></div>
          <div class="line small"><span>匹配 {{results.length}} 项 · 可直装 {{results.filter(r=>r.token).length}} 项</span><div class="actions"><button class="link" :disabled="!l.current||!(l.allowed('mods')||l.allowed('beauty'))||l.loading" @click="l.refreshMarket"><RefreshCw/>刷新目录</button></div></div>
          <p v-if="l.loading" role="status">正在读取目录…</p>
           <p v-if="l.market.warnings.length" class="warning">部分上游不可用，保留已知目录；实际下载仍需通过 SHA-256 校验。</p>
          <div class="grid"><article v-for="a in results" :key="a.token||a.repo+a.label" class="card resource" :class="{rose:visual(a)}">
            <div class="actions"><i><component :is="icon(a)"/></i><div class="grow"><strong>{{a.label}}</strong><p>{{a.kind}} <span v-if="a.game">· {{a.game}}</span></p></div></div>
            <p class="cut" v-if="a.author">{{l.safeText(a.author,'')}}</p>
            <p v-if="a.hint" class="warning">{{a.hint}}</p>
             <p class="cut" :title="a.file">{{l.safeText(a.file,'')}}</p><p v-if="a.key==='images'||a.key==='ucb'" class="warning">{{(a.key==='images'?'启用可能覆盖 Lyra 美化':'预发布版本')}}</p>
            <div v-if="!a.token" class="index-note"><small>仅索引 · {{a.reason}}</small><p>{{a.repo}}</p><button v-if="a.repo&&a.reason!=='本地索引'" @click="copyRepo(a.repo)">复制作者仓库地址</button></div>
            <div v-else class="actions bottom"><small :title="a.sha256">{{bytes(a.size)}}<br>{{a.date}}</small><div class="push"></div><button v-if="a.mid" @click="l.go('mods')"><Check/>{{a.enabled?'已启用':'已下载'}} · 管理</button><button v-else-if="a.token" class="secondary" :disabled="!l.allowed(visual(a)?'beauty':'mods')||l.pending(a.token)" @click="l.download(a)"><Download/>{{l.pending(a.token)?'下载中':'一键下载'}}</button></div>
          </article></div><p v-if="!l.loading&&!results.length" class="empty">没有匹配的资源，试试其他关键词或分类。</p>
        </template>
        <template v-else-if="l.page==='studio'"><Studio v-if="l.current?.exists" :key="l.selected" :version-id="l.selected" :version-name="l.current.name"/><p class="empty" v-else>请先选择有效的本地版本。</p></template>
        <template v-else-if="l.page==='mods'">
          <section class="card pad clash" v-if="conflictCount" role="status"><strong>发现 {{conflictCount}} 个模组涉及冲突或覆盖</strong><p>同一路径的替换可能是有意的。请先备份，再检查红色提示并按需调整顺序或停用其中一个。</p><button @click="q='';filter=filter==='conflicts'?'all':'conflicts'">{{filter==='conflicts'?'显示全部':'只看冲突'}}</button></section>
          <div class="line"><div><h3>外部模组 · {{enabled}} / {{l.mods.items.length}} 已启用</h3><p>{{android?'清空搜索和筛选后，点上下箭头调整顺序。重启游戏后生效。':'在未筛选时拖动排序，重启游戏后生效。'}}</p></div><button class="primary" @click="l.go('market')"><ShoppingBag/>浏览市场</button></div>

          <div class="filters"><label class="search"><Search/><input v-model="q" type="search" placeholder="查找已安装的模组"></label><select v-model="filter" aria-label="筛选模组"><option value="all">全部</option><option value="enabled">仅已启用</option><option value="beauty">美化与界面</option><option value="conflicts">仅冲突</option><option value="warnings">有提示</option></select></div>
          <p v-for="w in l.mods.warnings" :key="w" class="warning">{{w}}</p>
          <article v-for="(m,i) in filteredMods" :key="m.id" class="card row mod" :class="{over:hover===m.id,clash:!!m.conflicts?.length}" @dragover.prevent="hover=m.id" @drop.prevent="drop(m.id)">
            <div v-if="android" class="rank">{{i+1}}</div>
            <div v-else class="grip" :draggable="sortable" @dragstart="drag=m.id;$event.dataTransfer?.setData('text/plain',m.id)" @dragend="drag=hover='' "><GripVertical/>{{i+1}}</div>
            <div class="grow" :title="modTitle(m)"><strong>{{m.name}} <small>{{m.version}}</small></strong><p class="cut">{{m.file}}</p><p v-for="c in m.conflicts" :key="c" class="clash-note">⚠ {{c}}</p><p v-for="w in m.warnings" :key="w" class="warning">{{w}}</p></div>
            <div class="actions compact"><button title="上移" class="ghost" :disabled="!sortable||!i" @click="l.change('up',m.id)"><ArrowUp/></button><button title="下移" class="ghost" :disabled="!sortable||i===filteredMods.length-1" @click="l.change('down',m.id)"><ArrowDown/></button><button class="ghost" title="移除" @click="l.change('remove',m.id)"><Trash2/></button><button class="toggle" role="switch" :aria-label="m.name" :aria-checked="m.enabled" :class="{on:m.enabled}" @click="l.change(m.enabled?'disable':'enable',m.id)"></button></div>
          </article>
          <p v-if="!l.loading&&!filteredMods.length" class="empty">暂无符合条件的外部模组。</p>
          <details class="card" :open="filter==='conflicts'"><summary>游戏内嵌 · {{l.mods.embedded.length}} 个，只读</summary><div v-for="(m,i) in l.mods.embedded" v-show="filter!=='conflicts'||m.conflicts?.length" :key="i" class="row" :class="{clash:!!m.conflicts?.length}"><div class="grow">{{m.name}} <small>{{m.version}}</small><p v-for="c in m.conflicts" :key="c" class="clash-note">⚠ {{c}}</p></div></div></details>
        </template>
        <template v-else-if="l.page==='saves'">
          <section class="card pad"><h3>存档快照</h3><p>快照用于迁移游戏槽位。操作前请关闭游戏。归档 .save 只保存文件，不直接替换槽位。</p><p v-if="android" class="warning">{{storageWarning}}</p><button :disabled="!l.current?.exists" class="primary" @click="l.backup"><ShieldCheck/>备份当前版本</button></section>
          <details class="card"><summary>归档 .save 文件</summary><div class="row"><input v-if="!android" v-model="l.paths.save" placeholder=".save 路径"><button @click="l.browse('save')"><FolderOpen/>{{android?'选择 .save':'浏览'}}</button><button :disabled="!l.paths.save" @click="l.archive"><FileUp/>归档</button><p v-if="android&&l.paths.save">{{fileName(l.paths.save)}}</p></div></details>
          <div class="line"><h3>全部备份 · {{l.backups.length}}</h3></div>
          <article v-for="b in l.backups" :key="b.key" class="card row"><i><Database/></i><div class="grow"><strong>{{b.name}}</strong><p :title="b.sha256">{{b.created}} · {{bytes(b.size)}} · {{b.kind==='file'?'.save 文件':`${b.count} 个槽位`}}</p></div><button v-if="b.kind==='file'" @click="l.exportSave(b.key)"><FileDown/>导出</button><button v-else :disabled="!b.count||!l.current?.exists" @click="l.restore(b)"><RotateCcw/>恢复至当前版本</button></article>
          <p v-if="!l.backups.length&&!l.loading" class="empty">尚未创建备份</p>
        </template>
        <template v-else-if="l.page==='tasks'">
          <div class="line"><h3>本次启动 · {{l.active}} 项进行中</h3></div>
          <article v-for="j in l.jobs" :key="j.task" class="card pad">
            <div class="actions"><strong class="grow">{{j.label}}</strong><span class="tag">{{j.uncertain?'状态未知':j.op==='downloadApk'&&j.status==='complete'?'已下载':labels[j.status]||j.status}}</span>
              <button v-if="j.uncertain" @click="l.monitor(j)">重新查询</button><button v-else-if="j.status==='failed'" :disabled="!l.canStart(j.op,j.body)" @click="l.retry(j)">重试</button>
              <button v-else-if="android&&j.op==='downloadApk'&&j.status==='complete'" class="primary" :disabled="!l.allowed('apk')" @click="l.openInstaller(j)">打开安装器</button>
              <button v-else-if="j.status==='complete'" @click="l.go(j.op==='install'?'library':'mods',l.state.versions.some(g=>g.id===j.id)?j.id:'')">查看</button>
            </div>
            <p>{{j.target}}  · {{bytes(j.done)}} / {{bytes(j.total)}} <span v-if="j.speed&&j.status==='downloading'"> · {{bytes(j.speed)}}/s</span></p><progress max="100" :value="j.status==='complete'?100:j.percent||0"></progress><p class="warning" v-if="j.error">{{l.safeText(j.error,'任务失败，请稍后重试。')}}</p>
            <p v-if="j.op==='downloadApk'&&j.status==='complete'">请在系统安装器中确认安装。如需设置安装权限，返回后可再次点「打开安装器」。</p>
          </article>
          <section v-if="!l.jobs.length" class="empty card"><Clock3/><h3>暂无下载任务</h3><button class="secondary" @click="add('online')">浏览游戏版本</button></section>
        </template>
        <template v-else-if="l.page==='settings'&&android">
          <Health mobile/>
          <NetworkSettings mobile/>
          <section class="card pad"><h3>数据与备份</h3><p class="warning">{{storageWarning}}</p><button @click="l.go('saves')"><Database/>管理存档</button></section>
          <section class="card pad"><h3>DoL Launcher · Android ARM64 · v0.2.3-Xmas · 圣诞雪夜与资源黑名单</h3><p>内置模组资料：中文 Wiki 贡献者 · 修订 16777 · CC BY-SA 4.0。本地可导入游戏 APK / ZIP 和模组 ZIP / MODPACK。独立安装仅适用于在线 APK。模组可以执行脚本，请只启用信任的资源。</p></section>
        </template>
        <template v-else-if="l.page==='settings'">
          <Health/>
          <NetworkSettings/>
          <section class="card pad"><h3>游戏窗口大小</h3><p>以像素为单位，用英文逗号分隔宽度和高度。</p><form class="actions" @submit.prevent="l.settings"><input v-model.trim="l.windowSize" placeholder="1440,900" aria-label="宽度和高度"><button class="primary">保存设置</button></form></section>
          <section v-if="l.state.backup_dir" class="card pad"><h3>备份目录</h3><p>{{l.state.backup_dir}}</p></section>
          <section class="card pad"><h3>DoL Launcher · v0.2.3-Xmas · 圣诞雪夜与资源黑名单</h3><p>内置模组资料：中文 Wiki 贡献者 · 修订 16777 · CC BY-SA 4.0</p><p>Rust · WebView2　/　Vue 3</p><p>模组可以执行脚本，请只启用信任的资源。</p></section>
        </template>
      </div></main>
    </div>
    <nav v-if="android" class="dock" aria-label="主导航" :inert="(l.busy||!!l.question) || undefined">
      <button v-for="[key,label,glyph] of dock" :key="key" :class="{active:l.page===key&&!more}" :aria-current="l.page===key?'page':undefined" @click="more=false;l.go(key)"><component :is="glyph"/>{{label.replace('管理','')}}</button>
      <button :class="{active:more||extras.some(([key])=>key===l.page)}" :aria-expanded="more" @click="more=!more"><Layers/>更多<em v-if="l.active">{{l.active}}</em></button>
      <div v-if="more" class="sheet" @click.self="more=false">
        <div class="extra card">
          <button v-for="[key,label,glyph] of extras" :key="key" :class="{active:key===l.page}" @click="more=false;key==='install'?add(l.canCatalog()?'online':'zip'):l.go(key)"><component :is="glyph"/>{{label}}<em v-if="key==='tasks'&&l.active">{{l.active}}</em></button>
          <button @click="more=false"><X/>收起</button>
        </div>
      </div>
    </nav>
    <div v-if="l.busy" class="working" role="status"><LoaderCircle class="spin"/>正在处理…</div>
    <div class="toast" role="status" v-else-if="l.toast"><Check/>{{l.toast}}</div>
    <div v-if="l.question" class="shade" @click.self="l.question=null"><section class="card pad dialog" role="alertdialog" aria-modal="true" :aria-label="l.question.title"><h3>{{l.question.title}}</h3><p>{{l.question.text}}</p><div class="actions"><button @click="l.question=null">取消</button><button class="primary" @click="l.accept">确认</button></div></section></div>
  </div>
</template>

<style scoped>
.local-import{margin-bottom:16px}.import-help{margin:0 16px 6px}
.index-note{margin-top:auto;overflow-wrap:anywhere;user-select:text}.index-note p{font-size:12px;margin:5px 0}.index-note button{font-size:12px}
.clash {border:1px solid #ed687a!important;box-shadow:inset 3px 0 #ed687a!important;background:linear-gradient(95deg,#54253677,transparent),#211c30!important;overflow-wrap:anywhere}
.clash strong,.clash .clash-note,.clash-note {color:#ff9ca9!important;font-weight:650;white-space:normal!important;overflow-wrap:anywhere;line-height:1.6}
.clash-note {font-size:13px;margin:5px 0}.clash .grow{min-width:0}
</style>

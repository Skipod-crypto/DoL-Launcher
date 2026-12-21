<script setup lang="ts">
import { ref, shallowRef, computed, onMounted, onBeforeUnmount, watch } from 'vue'
import { Brush, Eraser, Pipette, Move, Hand, Undo2, Redo2, Trash2, Minus, Plus, Search, RefreshCw, Save, Layers, FilePlus2 } from 'lucide-vue-next'
import { api } from './launcher'
const props=defineProps<{versionId:string;versionName?:string}>()
const tools=[['画笔',Brush],['橡皮',Eraser],['吸色',Pipette],['移层',Move],['平移',Hand]] as const
const hints=['拖动绘制，透明度按每笔叠加。','擦除画层，不改变参考。','点击取色；透明处可吸取参考色。','拖动对齐；画布外像素会被裁掉，可撤销。','放大后拖动查看，不改变画层位置。']
const palette=['#f7f0e4','#f8c59b','#f098ae','#b7a1fa','#739ae6','#62c8ba','#4b476a','#231f37']
const tool=ref(0),color=ref('#b7a1fa'),size=ref(4),alpha=ref(100),opacity=ref(65),shown=ref(true)
const paint=ref<HTMLCanvasElement>(),guide=ref<HTMLCanvasElement>(),preview=ref<HTMLCanvasElement>(),view=ref<HTMLElement>(),box=ref<HTMLDialogElement>()
const w=ref(256),h=ref(256),nw=ref(256),nh=ref(256),model=ref(false),zoom=ref(1),fit=ref(1),coords=ref('')
const template='img/studio/我的设计.png'
const path=ref(template),base=ref(''),dirty=ref(false),draft=ref(''),message=ref(''),busy=ref(false)
const files=shallowRef<string[]>([]),q=ref(''),selected=ref(''),cut=ref(false),limit=ref(50),listing=ref(false),listError=ref('')
const hits=computed(()=>q.value?files.value.filter(p=>p.includes(q.value.trim())):files.value)
const source=computed(()=>selected.value || (/^img\/.+\.png$/.test(q.value.trim())?q.value.trim():hits.value[0]||''))
const valid=computed(()=>{
 const parts=path.value.split('/')
 return parts.length>=3&&parts[0]==='img'&&/^.+\.png$/.test(parts[parts.length-1])&&parts.every(p=>/^[\u3400-\u9fffA-Za-z0-9 _().-]+$/.test(p)&&p.trim()===p&&!p.endsWith('.'))
})
function ctx(c:HTMLCanvasElement){return c.getContext('2d')!}
function surface(src?:HTMLCanvasElement){const c=document.createElement('canvas');c.width=w.value;c.height=h.value;if(src)ctx(c).drawImage(src,0,0);return c}
function clear(c:HTMLCanvasElement){ctx(c).clearRect(0,0,c.width,c.height)}
// Only the preview composites both sources. Paint stays transparent.
function display(){const c=preview.value!;clear(c);if(shown.value)ctx(c).drawImage(guide.value!,0,0);ctx(c).drawImage(paint.value!,0,0)}
function mannequin(c:HTMLCanvasElement){
 const g=ctx(c),unit=Math.min(c.width,c.height)/128
 g.save();g.translate((c.width-128*unit)/2,(c.height-128*unit)/2);g.scale(unit,unit)
 const ink='#38334e',light='#efe9df',mid='#b7b6cf',coat='#9a95c9',dark='#5d587e',mint='#83d2bf'
 function shape(fill:string,pts:number[],line=true){g.beginPath();g.moveTo(pts[0],pts[1]);for(let i=2;i<pts.length;i+=2)g.lineTo(pts[i],pts[i+1]);g.closePath();g.fillStyle=fill;g.fill();if(line){g.lineWidth=1.6;g.strokeStyle=ink;g.lineJoin='round';g.stroke()}}
 function mirror(draw:()=>void){draw();g.save();g.translate(128,0);g.scale(-1,1);draw();g.restore()}
 mirror(()=>{
  shape(dark,[48,68,65,68,64,81,60,110,47,110,46,93,44,81]);shape('#79759b',[48,78,52,80,52,105,49,105],false)
  shape(ink,[47,106,60,106,61,120,39,120,39,116,46,112]);shape(mid,[40,117,60,117,60,120,40,120],false)
  shape(dark,[29,72,38,74,35,82,30,84,27,80]);shape(coat,[46,40,36,45,25,73,37,78,48,58]);shape(light,[27,69,39,73,37,77,26,73],false)
 })
 shape(light,[45,41,57,36,72,36,83,41,79,55,82,74,46,74,49,55]);
 mirror(()=>{shape(coat,[44,42,54,37,62,47,61,75,43,75,47,55]);shape(dark,[46,64,57,62,57,65,46,67],false);shape(mid,[45,43,54,38,61,48,54,51],false)})
 shape(mid,[58,28,70,28,72,41,56,41]);shape(light,[49,12,54,6,73,6,79,13,78,26,72,34,66,37,61,37,54,33,49,26]);
 shape('#d2ccda',[51,23,56,30,65,34,72,32,67,36,61,36,55,32,51,26],false);shape(mint,[53,34,64,38,75,34,76,41,66,46,55,42]);shape(mint,[66,45,72,43,76,55,69,57]);g.restore()
}
function setBase(name='',img?:HTMLImageElement){const c=guide.value!;clear(c);if(img)ctx(c).drawImage(img,0,0);else mannequin(c);base.value=name;shown.value=true;display()}
function measure(){const v=view.value;if(v)fit.value=Math.max(.001,Math.min((v.clientWidth-16)/w.value,(v.clientHeight-16)/h.value))}
function scale(next:number){
 const v=view.value!,ratio=next/zoom.value;zoom.value=next
 const x=(v.scrollLeft+v.clientWidth/2)*ratio-v.clientWidth/2,y=(v.scrollTop+v.clientHeight/2)*ratio-v.clientHeight/2
 requestAnimationFrame(()=>v.scrollTo(next===1?0:x,next===1?0:y))
}
const undo=shallowRef<HTMLCanvasElement[]>([]),redo=shallowRef<HTMLCanvasElement[]>([])
function init(width:number,height:number,img?:HTMLImageElement,keep=false){
 const preserve=keep&&width===w.value&&height===h.value
 w.value=nw.value=width;h.value=nh.value=height
 for(const c of [paint.value!,preview.value!]){c.width=width;c.height=height}
 if(img)ctx(paint.value!).drawImage(img,0,0)
 if(!preserve){guide.value!.width=width;guide.value!.height=height;setBase()}
 undo.value=[];redo.value=[];coords.value='';dirty.value=false;scale(1);measure();display()
}
function history(before:HTMLCanvasElement){const max=Math.min(32,Math.floor(24*1024*1024/(4*w.value*h.value)));undo.value=[...undo.value,before].slice(-max);redo.value=[]}
function changed(){dirty.value=true;message.value='';display();queue()}
function travel(forward:boolean){
 const from=forward?redo:undo,to=forward?undo:redo
 if(!from.value.length||drag||busy.value)return
 const c=paint.value!;to.value=[...to.value,surface(c)];clear(c);ctx(c).drawImage(from.value[from.value.length-1],0,0);from.value=from.value.slice(0,-1);changed()
}
function nudge(dx:number,dy:number){if(drag||busy.value)return;const c=paint.value!,before=surface(c);history(before);clear(c);ctx(c).drawImage(before,dx,dy);changed()}
function shortcut(e:KeyboardEvent){if(e.target instanceof HTMLInputElement||box.value?.open)return;const k=e.key.toLowerCase();if((e.ctrlKey||e.metaKey)&&(k==='z'||k==='y')){e.preventDefault();travel(k==='y'||e.shiftKey)}}
type Point={x:number;y:number}
let drag:{id:number;action:number;start:Point;last:Point;before?:HTMLCanvasElement;mask?:HTMLCanvasElement;sx:number;sy:number;width:number;opacity:number;rgb:string}|undefined
function point(e:PointerEvent){const r=paint.value!.getBoundingClientRect();const x=Math.floor((e.clientX-r.left)*w.value/r.width),y=Math.floor((e.clientY-r.top)*h.value/r.height);coords.value=`${x}, ${y}`;return {x,y}}
function start(e:PointerEvent){
 if(drag||busy.value||e.button!==0||!e.isPrimary)return
 const p=point(e),c=paint.value!,v=view.value!
 if(tool.value===2){
  let data=ctx(c).getImageData(p.x,p.y,1,1).data
  if(!data[3]&&shown.value&&opacity.value)data=ctx(guide.value!).getImageData(p.x,p.y,1,1).data
  if(!data[3]){message.value='此处透明，请点选有颜色的像素。';return}
  color.value='#'+Array.from(data.slice(0,3),n=>n.toString(16).padStart(2,'0')).join('');tool.value=0;message.value='';return
 }
 c.setPointerCapture(e.pointerId)
 const pan=tool.value===4,a=pan?{x:e.clientX,y:e.clientY}:p
 drag={id:e.pointerId,action:tool.value,start:a,last:a,before:pan?undefined:surface(c),mask:tool.value<2?surface():undefined,sx:v.scrollLeft,sy:v.scrollTop,width:size.value,opacity:alpha.value/100,rgb:color.value}
 if(drag.mask)move(e)
}
function move(e:PointerEvent){
 const d=drag;if(!d){point(e);return}if(d.id!==e.pointerId)return
 if(d.action===4){view.value!.scrollTo(d.sx+d.start.x-e.clientX,d.sy+d.start.y-e.clientY);return}
 const p=point(e),g=ctx(paint.value!);clear(paint.value!)
 if(d.action===3){const x=p.x-d.start.x,y=p.y-d.start.y;g.drawImage(d.before!,x,y);coords.value=`Δ ${x}, ${y}`}
 else{
  const b=ctx(d.mask!),offset=Math.floor(d.width/2);b.fillStyle=d.rgb
  const dx=p.x-d.last.x,dy=p.y-d.last.y,steps=Math.min(4096,Math.max(1,Math.abs(dx),Math.abs(dy)))
  for(let i=0;i<=steps;i++)b.fillRect(d.last.x+Math.round(dx*i/steps)-offset,d.last.y+Math.round(dy*i/steps)-offset,d.width,d.width)
  g.drawImage(d.before!,0,0);g.save();g.globalAlpha=d.opacity;if(d.action===1)g.globalCompositeOperation='destination-out';g.drawImage(d.mask!,0,0);g.restore()
 }
 d.last=p;display()
}
function finish(e?:PointerEvent){
 if(!drag||(e&&drag.id!==e.pointerId))return
 const d=drag;drag=undefined;if(paint.value?.hasPointerCapture(d.id))paint.value.releasePointerCapture(d.id)
 if(d.before&&!(d.action===3&&d.last.x===d.start.x&&d.last.y===d.start.y)){history(d.before);changed()}
}
let epoch=0,owner='',timer:number|undefined,observer:ResizeObserver|undefined
const storageKey=()=>`dol.studio.v1:${owner||':local'}`
function queue(){clearTimeout(timer);draft.value='草稿待存';timer=window.setTimeout(persist,250)}
function persist(){
 clearTimeout(timer);timer=undefined
 try{
  localStorage.setItem(storageKey(),JSON.stringify({png:paint.value!.toDataURL(),path:path.value,base:base.value,refPng:base.value?guide.value!.toDataURL():null,dirty:dirty.value,shown:shown.value,opacity:opacity.value}))
  draft.value='本机草稿已存'
 }catch{draft.value='草稿未存：请检查本机存储空间'}
}
function flush(){finish();if(timer!==undefined)persist()}
function dimensions(a:number,b:number){return Number.isInteger(a)&&Number.isInteger(b)&&a>0&&b>0&&a<=1024&&b<=1024}
async function decode(png:string){
 if(typeof png!=='string'||!png.startsWith('data:image/png;base64,iVBORw0KGgo'))throw Error('仅支持有效 PNG 图片。')
 const bytes=new DataView(Uint8Array.from(atob(png.slice(22,54)),x=>x.charCodeAt(0)).buffer)
 if(!dimensions(bytes.getUint32(16),bytes.getUint32(20)))throw Error('画层或底图不能超过 1024 × 1024 px。')
 const img=new Image();img.src=png;await img.decode();return img
}
async function refresh(){
 if(!owner||listing.value)return
 const token=epoch;listing.value=true;listError.value=''
 try{const result=await api<{files:string[];truncated:boolean}>('studioList',{id:owner});if(token===epoch){files.value=result.files||[];cut.value=result.truncated;selected.value='';limit.value=50}}
 catch(e){if(token===epoch)listError.value=String(e)}finally{if(token===epoch)listing.value=false}
}
async function switchVersion(id:string){
 flush();box.value?.close();pending=undefined
 const token=++epoch;owner=id;busy.value=true;listing.value=false
 message.value=listError.value=draft.value=q.value=selected.value='';files.value=[];cut.value=false
 path.value=template;opacity.value=65;init(256,256);void refresh()
 try{
  const raw=localStorage.getItem(storageKey());if(!raw)return
  const doc=JSON.parse(raw),img=await decode(doc.png);if(token!==epoch)return
  init(img.width,img.height,img);path.value=doc.path;dirty.value=!!doc.dirty;draft.value='已载入本机草稿'
  if(doc.refPng){const refImg=await decode(doc.refPng);if(token!==epoch)return;setBase(doc.base,refImg)}
  opacity.value=doc.opacity??65;shown.value=doc.shown!==false;display()
 }catch{if(token===epoch)draft.value='本机草稿无法读取'}finally{if(token===epoch)busy.value=false}
}
const question=ref(''),detail=ref(''),accept=ref('')
let pending:(()=>void)|undefined
function ask(title:string,info:string,action:string,fn:()=>void){if(busy.value||drag)return;question.value=title;detail.value=info;accept.value=action;pending=fn;box.value!.showModal()}
function confirmAction(){const fn=pending;pending=undefined;box.value!.close();fn?.()}
function replace(fn:()=>void){if(dirty.value)ask('替换当前画层？','此版本仅保留一份本机草稿。替换将丢失未保存的修改和撤销记录。','替换画层',fn);else fn()}
function create(){
 const a=nw.value,b=nh.value;if(!dimensions(a,b)){message.value='宽高须为 1–1024 的整数。';return}
 replace(()=>{init(a,b,undefined,!model.value);if(model.value){mannequin(paint.value!);shown.value=false}path.value=template;tool.value=0;changed();message.value='新画层已创建，请按需要更改保存路径。'})
}
function clearLayer(){ask('清空画层？','仅清除画层像素，参考和游戏文件不变。可撤销。','确认清空',()=>{history(surface(paint.value!));clear(paint.value!);changed()})}
const localBase=ref(false)
function fileInput(e:Event){const input=e.target as HTMLInputElement,file=input.files?.[0];input.value='';if(file)void load(localBase.value,file)}
async function load(asBase:boolean,file?:File){
 const name=file?.name||source.value,token=epoch
 if((!owner&&!file)||!name||busy.value||drag)return
 busy.value=true;message.value=''
 try{
  let png:string
  if(file){
   if(file.size>6*1024*1024)throw Error('导入文件不能超过 6 MiB。')
   png=await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(Error('读取失败'));reader.readAsDataURL(file)})
  }else png=(await api<{png:string}>('studioRead',{id:owner,path:name})).png
  const img=await decode(png);if(token!==epoch)return
  busy.value=false
  if(asBase){
   if(img.width!==w.value||img.height!==h.value)ask('底图尺寸与画层不同',`底图为 ${img.width} × ${img.height}。按底图新建空白画层会替换本机草稿，当前画层未保存的修改会丢失。`,'按底图新建',()=>{init(img.width,img.height);path.value=template;setBase(name,img);queue()})
   else{setBase(name,img);queue()}
  }else replace(()=>{init(img.width,img.height,img,true);path.value=file?template:name;dirty.value=!!file;tool.value=0;queue();message.value=`已打开画层 · ${name}`})
 }catch(e){if(token===epoch)message.value=`读取失败：${String(e)}`}finally{if(token===epoch)busy.value=false}
}
function publish(restore:boolean){
 if(!owner||!valid.value)return
 const target=path.value,id=owner,token=epoch
 const info=restore?'撤下此路径的画作覆盖，保留历史和本机草稿。':`将 ${w.value} × ${h.value} 画层作为独立 PNG 覆盖保存，不包含参考。透明区域也会替换原图。`
 ask(restore?'撤下当前覆盖？':'保存进游戏？',`${props.versionName||id} · ${target}\n${info} 请重启游戏查看。`,restore?'确认撤下':'确认保存',async()=>{
  busy.value=true;message.value=''
  try{
   if(restore)await api('studioRestore',{id,path:target})
   else{
    const png=paint.value!.toDataURL('image/png')
    if(png.length>956000||(png.length-22)*.75-(png.endsWith('==')?2:png.endsWith('=')?1:0)>700*1024)throw Error('PNG 超过 700 KiB，请简化画面或缩小图片后重试。')
    await api('studioSave',{id,path:target,png})
   }
   if(token!==epoch)return
   dirty.value=restore;persist();message.value=`${restore?'覆盖已撤下，画层仍在草稿中':'已保存到独立覆盖层'}。请重启游戏查看。`;void refresh()
  }catch(e){if(token===epoch)message.value=`${restore?'撤下':'保存'}失败：${String(e)}`}finally{if(token===epoch)busy.value=false}
 })
}
function visibility(){if(document.hidden)flush()}
onMounted(()=>{observer=new ResizeObserver(measure);observer.observe(view.value!);window.addEventListener('pagehide',flush);document.addEventListener('visibilitychange',visibility);void switchVersion(props.versionId)})
watch(()=>props.versionId,id=>{if(paint.value)void switchVersion(id)})
onBeforeUnmount(()=>{flush();epoch++;observer?.disconnect();window.removeEventListener('pagehide',flush);document.removeEventListener('visibilitychange',visibility)})
</script>

<template>
<section class="studio" data-testid="studio" @keydown="shortcut">
 <div class="bar"><div class="grow"><h3>造型画板</h3><p>{{ versionName || versionId || '本机练习 · 选择版本后可读写素材' }}</p></div><small :class="{warning:draft.includes('未存')||draft.includes('无法')}">{{ dirty?'● ':'' }}{{ busy?'处理中…':draft||'每个版本一份本机草稿' }}</small></div>
 <div class="card">
  <div class="bar"><label class="find"><Search/><input v-model="q" data-testid="studio-search" type="search" placeholder="搜索 PNG 路径（区分大小写）" aria-label="搜索本地素材" @input="selected='';limit=50"/></label><button aria-label="刷新素材" :disabled="!versionId||listing||busy" @click="refresh"><RefreshCw :class="{spin:listing}"/></button></div>
  <div class="bar files">
   <select :value="selected||hits[0]||''" aria-label="本地 PNG" @change="selected=($event.target as HTMLSelectElement).value"><option v-if="!hits.length" value="">{{ listing?'读取中…':'暂无匹配的素材' }}</option><option v-for="p in hits.slice(0,limit)" :key="p" :value="p">{{ p }}</option></select>
   <button class="secondary" data-testid="studio-open" :disabled="!source||busy||!versionId" @click="load(false)"><Layers/>打开为画层</button><button data-testid="studio-base" :disabled="!source||busy||!versionId" @click="load(true)">用作底图</button>
  </div>
  <div class="bar"><small>{{ hits.length }} 个匹配{{ cut?' · 列表截断，可粘贴完整路径':'' }}</small><button v-if="hits.length>limit" class="link" @click="limit+=50">再显示 50 个</button><small class="grow">{{ source }}</small></div>
  <p v-if="listError" class="warning">{{ listError }}</p>
  <details><summary><FilePlus2/> 新建模型或画层 · 导入本机 PNG</summary>
   <div class="bar"><label>宽 <input v-model.number="nw" type="number" min="1" max="1024"/></label><label>高 <input v-model.number="nh" type="number" min="1" max="1024"/></label><label><input v-model="model" type="checkbox"/>复制着衣人台</label><button :disabled="busy" @click="create">新建</button></div>
   <p>默认新建透明画层；勾选后人台成为可修改、可保存的像素。修改已有模型请直接打开为画层。</p>
   <div class="bar"><label><input v-model="localBase" type="checkbox"/>导入为底图</label><input aria-label="导入本机 PNG" type="file" accept="image/png" :disabled="busy" @change="fileInput"/></div>
  </details>
 </div>
 <div class="card">
  <div class="bar tools"><button v-for="(t,i) in tools" :key="t[0]" :aria-pressed="tool===i" :class="{secondary:tool===i}" @click="tool=i"><component :is="t[1]"/>{{ t[0] }}</button>
   <div class="bar history"><button aria-label="撤销" title="撤销 Ctrl+Z" :disabled="!undo.length||busy" @click="travel(false)"><Undo2/></button><button aria-label="重做" title="重做 Ctrl+Y" :disabled="!redo.length||busy" @click="travel(true)"><Redo2/></button><button aria-label="清空画层" title="清空画层" :disabled="busy" @click="clearLayer"><Trash2/></button></div>
  </div>
  <div class="bar colors"><input v-model="color" type="color" aria-label="自选颜色" @input="tool=0"/><button v-for="s in palette" :key="s" class="swatch" :aria-label="'颜色 '+s" :aria-pressed="color===s" :style="{'--swatch':s}" @click="color=s;tool=0"></button><small>{{ color.toUpperCase() }}</small></div>
  <div class="bar sliders"><label>笔宽 <input v-model.number="size" type="range" min="1" max="48"/>{{ size }} px</label><label>不透明度 <input v-model.number="alpha" type="range" min="1" max="100"/>{{ alpha }}%</label></div>
  <div class="bar ruler"><small class="grow">{{ w }} × {{ h }} px</small><small>{{ coords }}</small><button aria-label="缩小" :disabled="zoom<=1" @click="scale(zoom/2)"><Minus/></button><button @click="scale(1)">{{ zoom===1?'适应':zoom+'×' }}</button><button aria-label="放大" :disabled="zoom>=16" @click="scale(zoom*2)"><Plus/></button></div>
  <div class="stage">
   <div ref="view" class="viewport"><div class="center"><div class="stack" :style="{width:w*fit*zoom+'px',height:h*fit*zoom+'px'}">
    <canvas ref="guide" aria-label="参考底图" :style="{opacity:shown?opacity/100:0}"></canvas>
    <canvas ref="paint" class="paint" data-testid="studio-canvas" :style="{cursor:tool===4?'grab':tool===3?'move':'crosshair'}" aria-label="透明绘制画层" tabindex="0" @pointerdown.prevent="start" @pointermove="move" @pointerup="finish" @pointercancel="finish" @lostpointercapture="finish" @contextmenu.prevent></canvas>
   </div></div></div>
   <div class="preview"><strong>侧栏预览</strong><small>实时合成</small><canvas ref="preview" data-testid="studio-preview" aria-label="侧栏合成预览"></canvas><small>{{ shown?'底图 + 画层':'仅画层' }}</small><button :disabled="busy" @click="shown=!shown;display();queue()">{{ shown?'隐藏底图':'显示底图' }}</button></div>
  </div>
  <p>{{ hints[tool] }}</p>
  <div v-if="tool===3" class="bar"><small>微调 1 px</small><button v-for="(a,i) in ['←','↑','↓','→']" :key="a" @click="nudge([-1,0,0,1][i],[0,-1,1,0][i])">{{ a }}</button></div>
  <div class="bar ruler"><small class="grow" :title="base">底图 · {{ base.split('/').pop()||'着衣人台' }}</small><label>描摹 <input v-model.number="opacity" type="range" min="0" max="100" :disabled="!shown||busy" @change="queue"/>{{ opacity }}%</label><button v-if="base" :disabled="busy" @click="setBase();queue()">换回人台</button></div>
  <small>底图仅辅助对齐，不会写入 PNG。侧栏以原色叠图，未模拟游戏染色、动画及遮挡。</small>
 </div>
 <div class="card">
  <label for="studio-target"><strong>保存到当前版本</strong> · 最大 1024 × 1024 / 700 KiB</label>
  <input id="studio-target" v-model="path" class="full" :disabled="busy" spellcheck="false" placeholder="img/目录/文件名.png" @input="dirty=true;queue()"/>
  <p v-if="!valid" class="warning">请填写 img/目录/文件名.png；各段限中英文、数字、空格、下划线、短横线、英文括号和点，不以点或空格结尾。</p>
  <div class="bar"><button class="primary" data-testid="studio-save" :disabled="!versionId||!valid||busy" @click="publish(false)"><Save/>保存进游戏</button><button :disabled="!versionId||!valid||busy" @click="publish(true)">撤下覆盖</button></div>
  <p>建议沿用现有服装、发型或模型的原路径和尺寸。未被引用的新文件不会自动成为装备。保存或撤下后请重启游戏；不同版本与美化包的路径、图层顺序及兼容性可能不同。</p>
 </div>
 <div v-if="message" class="bar feedback" role="status"><p class="grow">{{ message }}</p><button class="ghost" @click="message=''">关闭</button></div>
 <dialog ref="box" aria-labelledby="studio-question"><h3 id="studio-question">{{ question }}</h3><p>{{ detail }}</p><div class="bar"><button autofocus @click="box?.close()">取消</button><button class="primary" data-testid="studio-confirm" @click="confirmAction">{{ accept }}</button></div></dialog>
</section>
</template>

<style scoped>
.studio{container-type:inline-size;display:grid;grid-template-columns:minmax(0,1fr);gap:12px;min-width:0;max-width:100%;overflow-wrap:anywhere}
.studio .card{padding:15px;display:grid;grid-template-columns:minmax(0,1fr);gap:10px}
.bar,.studio label,.studio summary{display:flex;align-items:center;gap:8px;min-width:0}.bar{flex-wrap:wrap}.studio label,.studio summary{font-size:13px}.studio summary{padding:6px 0;color:var(--accent)}
.studio button{padding:7px 11px;gap:6px;max-width:100%}.studio button[aria-pressed=true]{border-color:var(--accent)}
.find{flex:1;border:1px solid var(--line);border-radius:10px;padding:0 10px;background:#14131e;color:var(--sub)}.find input{padding-left:0;border:0;color:var(--fg)}
.files select{flex:1 1 245px;width:0;max-width:100%;text-overflow:ellipsis}.studio details{border-top:1px solid var(--line);padding-top:4px}.studio details p{margin:8px 0}.studio input[type=number]{width:84px}.studio input[type=checkbox]{accent-color:var(--accent);width:17px;height:17px;min-height:0;flex:none}.studio input[type=file]{max-width:100%;flex-basis:190px}
.history{margin-left:auto}.colors{gap:4px}.studio input[type=color]{flex:none;width:44px;padding:3px;cursor:pointer}
.studio .swatch{padding:0;flex:0 1 34px;width:34px;min-width:23px;background:none;border:1px solid transparent}.studio .swatch:after{content:'';display:block;width:23px;height:23px;border-radius:7px;background:var(--swatch);box-shadow:inset 0 0 0 1px #ffffff25}.colors small{font-family:monospace;margin-left:6px}
.sliders label{flex:1 1 180px;max-width:350px}.studio input[type=range]{flex:1;accent-color:var(--accent);min-width:40px;max-width:150px;width:90px;min-height:25px;padding:0;cursor:pointer;margin:0}
.ruler{border-top:1px solid var(--line);padding-top:9px;font-variant-numeric:tabular-nums}.ruler button{padding:5px 9px;min-height:32px}
.stage{display:grid;grid-template-columns:minmax(0,1fr) clamp(92px,23%,210px);gap:10px;min-width:0}.viewport,.preview{border:1px solid #403b54;border-radius:11px;background:#100f19;min-width:0}
.viewport{height:clamp(285px,51vh,550px);overflow:auto;overscroll-behavior:contain}.center{display:flex;width:max-content;min-width:100%;min-height:100%;align-items:center;justify-content:center}
.stack{position:relative;flex:none;background:conic-gradient(#292837 25%,#22212e 0 50%,#292837 0 75%,#22212e 0) 0 0 / 22px 22px;box-shadow:0 0 0 1px #ffffff24}
.stack canvas{position:absolute;inset:0;width:100%;height:100%;max-width:none;image-rendering:pixelated}.studio .paint{touch-action:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none}
.preview{display:flex;flex-direction:column;align-items:center;text-align:center;gap:6px;padding:14px 6px;background:linear-gradient(#262236,#13121d 75%);font-size:13px}
.preview canvas{width:100%;height:auto;min-height:0;max-height:29vh;object-fit:contain;margin:auto 0;image-rendering:pixelated;background:radial-gradient(ellipse,#44395855,transparent 70%)}.preview strong{color:#ddd2fa}.preview button{font-size:12px;padding-inline:7px}
.studio .primary{flex:1;max-width:260px}.feedback{position:sticky;bottom:8px;z-index:1;background:#302949;border:1px solid #67568c;padding:8px 13px;border-radius:11px;box-shadow:0 6px 20px #08051566}.feedback p{margin:0;color:var(--fg);max-height:18vh;overflow:auto}
.studio dialog{color:var(--fg);background:var(--ink);border:1px solid var(--line);padding:22px;border-radius:16px;width:min(90vw,410px);margin:auto}.studio dialog::backdrop{background:#090714bb}.studio dialog p{white-space:pre-line;margin:14px 0 20px}.studio dialog .bar{justify-content:flex-end}
@container (max-width:560px){
 .studio .card{padding:10px;gap:8px}.bar{gap:6px}.studio button{padding-inline:9px}.files select{flex-basis:100%;width:100%}.files button{flex:1}
 .tools>button{flex:1;padding:7px 3px;gap:3px}.history{margin:0}.tools .history button{padding-inline:12px}.colors{gap:2px}.studio .swatch{flex:1}.colors small{display:none}
 .sliders label{flex:1 1 140px;font-size:12px;gap:4px}.sliders label:last-child{flex-grow:1.25}.stage{gap:6px;grid-template-columns:minmax(0,1fr) 84px}.preview{padding:12px 3px}.preview button{padding-inline:4px}
 .ruler small{font-size:11px}.viewport{height:clamp(250px,36vh,355px)}.preview canvas{max-height:120px}.ruler input[type=range]{max-width:78px}
}
</style>

'use strict';
const $ = id => document.getElementById(id);
const esc = x => String(x ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const btn = (action,label,key='',cls='') => `<button class="${cls}" data-action="${action}" data-key="${esc(key)}">${esc(label)}</button>`;
const row = (title,info,tools='',extra='') => `<div class="row"><div><h3>${esc(title)}</h3><p>${esc(info)}</p>${extra}</div><div class="tools">${tools}</div></div>`;
const box = (title,info,body='') => `<section class="box"><h3>${esc(title)}</h3><p>${esc(info)}</p>${body}</section>`;
const pathBox = (kind,action,label,value='') => `<div class="tools"><input aria-label="本机路径" id="${action}" placeholder="输入绝对路径，或点击浏览" value="${esc(value)}">${btn('pick','浏览',kind+':'+action)}${btn(action,label,'','primary')}</div>`;
const size = n => n < 1048576 ? (n/1024).toFixed(1)+' KB' : (n/1048576).toFixed(1)+' MB';
let state, current, page, busy=false, found=[];
let marketItems=[], marketKind='all', marketQuery='', marketMode='all';
const beautyKinds=['美化包','基础图片','美化工具','外观与界面'];
const hints={ucb:'独立美化包 · 作者标记为预发布',images:'基础资源，不是换肤包。启用可能覆盖 Lyra 自带美化。',switch:'切换已安装的美化，不含美化素材。',maple:'安装前请核对其他模组要求的框架版本。',chs:'汉化整合版可能已经内嵌，请避免重复启用。'};
function renderMarket(){
  const q=marketQuery.trim().toLowerCase();
  const list=marketItems.filter(a=>(marketKind==='all'||(marketKind==='beauty')===beautyKinds.includes(a.kind))&&
    (marketMode==='all'||(marketMode==='direct')===Boolean(a.token))&&
    [a.label,a.file,a.kind,a.repo,a.author,a.alias,a.boot].join(' ').toLowerCase().includes(q));
  const direct=list.filter(a=>a.token).length;
  $('marketCount').textContent=`当前结果 ${list.length}　·　一键下载 ${direct}　·　仅跳转 ${list.length-direct}`;
  $('results').innerHTML=list.map(a=>{
    const href=a.link||`https://github.com/${a.repo}/releases`;
    const link=text=>`<a href="${esc(href)}" target="_blank" rel="noopener noreferrer">${esc(text)} ↗</a>`;
    if(!a.token)return row(a.label+'　·　'+a.kind,`${a.author}　·　${a.reason}`,link('前往作者页'),`<small>${esc(a.repo)}</small>`);
    const action=a.mid?btn(beautyKinds.includes(a.kind)?'beauty':'mods',a.enabled?'已启用 · 管理':'已下载 · 管理'):btn('getMod','一键下载',a.token,'primary');
    const meta=`${a.file}　·　${size(a.size)}　·　${a.date}`;
    const info=`${a.game?'游戏版本 '+a.game:'请核对游戏兼容性'}　${a.hint||hints[a.key]||''}`;
    const source=link(a.author||a.repo);
    return row(a.label+'　·　'+a.kind,meta,action,`<p class="${a.key==='images'?'warn':''}">${esc(info)}</p><small title="SHA-256: ${esc(a.sha256)}">来源　${source}</small>`);
  }).join('')||'<p class="empty">没有符合筛选条件的包。</p>';
}
async function loadMarket(update=false){
  note(update?'正在刷新 GitHub 发行信息…':'');
  const data=await api('market',{id:current.id,refresh:update});
  marketItems=data.items;
  $('content').innerHTML=box('在线资源　·　'+current.name,'一键下载只导入当前版本，不自动启用。仅跳转的项目请先阅读作者说明，勿导入源码包。',
    `<div class="tools"><select id="marketKind" aria-label="资源类型"><option value="all">全部资源</option><option value="mods">模组</option><option value="beauty">美化与界面</option></select><select id="marketMode" aria-label="获取方式"><option value="all">全部方式</option><option value="direct">可一键下载</option><option value="links">仅跳转</option></select><input id="marketQuery" aria-label="搜索资源" placeholder="搜索名称、文件名或作者" value="${esc(marketQuery)}">${btn('updateMarket','刷新基础源')}</div>`+
    `<p><a href="https://degreesoflewditycn.miraheze.org/wiki/模组列表" target="_blank" rel="noopener noreferrer">中文 Wiki · 模组列表 ↗</a>　收录 ${data.wikiCount} 条公开 JML 记录（修订 ${data.revision}）。多款附件分列。刷新仅更新原有基础源，不改变 Wiki 快照。</p><h3 id="marketCount"></h3>`+
    (data.missing.length?`<p class="warn">未找到与此游戏版本匹配的附件：${esc(data.missing.join('、'))}</p>`:'')+
    data.warnings.map(w=>`<p class="warn">保留原目录 · ${esc(w)}</p>`).join(''))+'<div id="results"></div>';
  $('marketKind').value=marketKind;
  $('marketMode').value=marketMode;
  $('marketMode').onchange=e=>{marketMode=e.target.value;renderMarket();};
  $('marketKind').onchange=e=>{marketKind=e.target.value;renderMarket();};
  $('marketQuery').oninput=e=>{marketQuery=e.target.value;renderMarket();};
  renderMarket();note();
}
async function api(op,body={}) {
  const r=await fetch('/api/'+op,{method:'POST',headers:{'Content-Type':'application/json','X-Launcher':'1'},body:JSON.stringify(body)});
  if(!r.ok) throw Error('服务响应异常：'+r.status);
  const result=await r.json();
  if(!result.ok) throw Error(result.error || '操作失败');
  return result.data;
}
function note(message='',error=false){
  $('notice').textContent=message; $('notice').hidden=!message; $('notice').className=error?'error':'';
}
async function refresh(id,tab='overview') {
  state=await api('state');
  current=state.versions.find(v=>v.id===(id||state.last_opened)) || state.versions[0];
  $('num').textContent=state.versions.length;
  $('library').innerHTML=state.versions.map(v=>`<button data-action="select" data-key="${esc(v.id)}" class="${v===current?'active':''}"><small>${esc(v.game_version||'本地版本')}　·　${v.exists?':'+v.port:'文件缺失'}</small>${esc(v.name)}</button>`).join('') || '<p>尚未添加游戏。可直接登记已有目录，无需复制。</p>';
  await show(current?tab:tab==='settings'?tab:'add');
}
async function show(tab){
  page=tab; note();
  const detail=!['add','settings'].includes(page), c=$('content');
  $('hero').hidden=$('tabs').hidden=!detail;
  $('crumb').textContent=detail?'游戏库　/　版本管理':tab==='settings'?'启动器　/　设置':'游戏库　/　添加版本';
  if(detail){
    $('title').textContent=current.name;
    $('meta').textContent=(current.game_version||'本地版本')+'　/　'+(current.has_modloader?'ModLoader':'未检测到 ModLoader')+'　/　:'+current.port;
    $('path').textContent=current.path;
    $('play').disabled=!current.exists;
    document.querySelectorAll('#tabs button').forEach(b=>b.classList.toggle('active',b.dataset.action===tab));
  }
  c.innerHTML='';
  if(tab==='market')return loadMarket();
  if(tab==='overview'){
    c.innerHTML=row('上次启动',current.last_played||'尚未通过启动器打开',btn('saves','管理存档'))+
      row('独立存档空间','http://127.0.0.1:'+current.port+' · 原浏览器的存档请先在游戏内导出，再从新窗口导入。',btn('mods','管理模组'))+
      box('版本信息',`登记于 ${current.installed_at}　·　${current.tag||'本地导入'}　${current.variant||''}`,`<div class="tools"><input id="alias" maxlength="160" aria-label="版本名称" value="${esc(current.name)}">${btn('rename','重命名')}${btn('forget','移出列表','','danger')}</div>`);
  } else if(tab==='add'){
    c.innerHTML='<h2>添加游戏版本</h2>'+box('扫描已有安装','扫描盘符下一级目录，或指定游戏文件夹。登记不移动、不改写原游戏。',pathBox('folder','scan','扫描','D:\\')+'<div id="found"></div>')+
      box('本地安装包','选择包含游戏 HTML 的完整 ZIP，安装到启动器的数据目录。',pathBox('zip','zip','安装 ZIP'))+
      box('在线发行版','从 GitHub 获取最近 6 次发布。Lyra 为第三方整合包，美化组合随版本安装。请只运行可信内容。',`<div class="tools"><select id="source" aria-label="发行来源"><option value="lyra">Lyra 整合包</option><option value="chs">汉化组构建</option><option value="vanilla">原版 + ModLoader</option></select>${btn('catalog','获取目录')}</div><div id="releases"></div>`);
  } else if(tab==='settings'){
    c.innerHTML='<h2>启动器设置</h2>'+box('独立浏览器',state.edge||'未检测到 Edge 或 Chrome',`<label for="win">窗口宽度,高度</label><input id="win" value="${esc(state.settings.window_size)}"><label for="mirrors">备用 HTTPS 镜像（每行一个）</label><textarea id="mirrors" rows="3" placeholder="留空只使用 GitHub">${esc(state.settings.mirrors)}</textarea><p>仅对提供 SHA-256 摘要的资源在直连失败后尝试镜像。</p>${btn('saveSettings','保存设置','','primary')}`)+box('备份目录',state.backup_dir);
  } else if(tab==='mods'||tab==='beauty'){
    c.textContent='读取模组信息…';
    const m=await api('mods',{id:current.id}), filter=i=>tab==='mods'||i.beauty;
    const items=m.items.filter(filter), embedded=m.embedded.filter(filter);
    c.innerHTML=box(tab==='mods'?'外部模组':'美化包 · 按名称识别','导入副本后需手动启用，重启游戏生效。下方顺序为请求顺序；游戏内旁加载可能覆盖本清单。请只安装可信 ZIP。',btn('market',tab==='mods'?'在线下载模组':'在线下载美化包',tab,'primary')+'<p>或从本地导入</p>'+pathBox('zip','modInstall','导入 ZIP'))+
      m.warnings.map(w=>`<p class="warn">${esc(w)}</p>`).join('')+`<h3>已启用 ${items.filter(i=>i.enabled).length} / ${items.length}</h3>`+
      (items.map(i=>row(i.name+'　'+i.version,i.file,btn('mod',i.enabled?'停用':'启用',(i.enabled?'disable':'enable')+':'+i.id,i.enabled?'primary':'')+btn('mod','↑','up:'+i.id)+btn('mod','↓','down:'+i.id)+btn('mod','移除','remove:'+i.id),i.warnings.map(w=>`<p class="warn">${esc(w)}</p>`).join(''))).join('')||'<p class="empty">没有匹配的外部包。</p>')+
      `<details><summary>游戏内嵌 · ${embedded.length} 个（只读）</summary>${embedded.map(i=>row(i.name,i.version)).join('')}</details>`;
  } else if(tab==='saves'){
    const list=await api('backups');
    c.innerHTML=box('槽位快照','请先关闭游戏窗口。快照只含此版本 IndexedDB 的 saves 和 details，不含浏览器设置。可从下列其他版本迁移，游戏与模组版本须自行确认兼容。',btn('backup','备份当前版本','','primary'))+
      box('归档 .save 文件','保留原始字节。下载后请在游戏内导入，不直接替换浏览器槽位。',pathBox('save','importSave','归档'))+
      `<h3>全部备份 · ${list.length}</h3>`+list.map(i=>row(i.name,`${i.created}　·　${i.kind==='file'?'文件':i.count+' 个槽位'}　·　${size(i.size)}`,i.kind==='file'?`<a download href="/files/${esc(i.key)}">下载 .save</a>`:i.count?btn('restore','恢复至当前版本',i.key):'空快照',`<small title="${esc(i.sha256)}">SHA-256　${esc(i.sha256.slice(0,16))}…</small>`)).join('');
  }
}
async function install(body,op='install'){
  const {task}=await api(op,body);
  const labels={starting:'准备安装',connecting:'连接下载源',downloading:'下载中',done:'下载结束',verifying:'校验文件',extracting:'解压中',registering:'登记中'};
  for(;;){
    const t=await api('task',{task});
    if(t.status==='failed') throw Error(t.error);
    if(t.status==='complete'){
      if(op==='downloadMod'){
        const item=marketItems.find(a=>a.token===body.token);
        item.mid=t.mid;renderMarket();
        note(`已导入「${t.label}」。点击「已下载 · 管理」查看依赖并手动启用。`);
      }else{await refresh(t.id);note('安装完成');}
      return;
    }
    note((labels[t.status]||t.status)+(t.total?`　${size(t.done||0)} / ${size(t.total)}　${Math.floor(t.percent||0)}%`:''));
    await new Promise(resolve=>setTimeout(resolve,500));
  }
}
async function bridge(id,op,snapshot){
  const {url}=await api('bridge',{id}), origin=new URL(url).origin;
  return new Promise((resolve,reject)=>{
    const frame=document.createElement('iframe');frame.hidden=true;
    function finish(err,data){clearTimeout(timer);window.removeEventListener('message',receive);frame.remove();if(err)reject(err);else resolve(data);}
    function receive(e){
      if(e.origin!==origin||e.source!==frame.contentWindow)return;
      finish(e.data.ok?null:Error(e.data.error),e.data.data);
    }
    const timer=setTimeout(()=>finish(Error('桥接超时，操作结果未知。请检查存档后再操作。')),30000);
    window.addEventListener('message',receive);
    frame.onload=()=>frame.contentWindow.postMessage({op,snapshot},origin);
    frame.src=url;document.body.append(frame);
  });
}
async function backup(id){return api('backup',{id,snapshot:await bridge(id,'read')});}
async function act(a,k){
  const id=current?.id;
  if(a==='market'){marketKind=k||'all';marketMode='all';marketQuery='';return show('market');}
  if(a==='updateMarket')return loadMarket(true);
  if(a==='getMod')return install({id,token:k},'downloadMod');
  if(['overview','mods','beauty','saves','settings','add'].includes(a))return show(a);
  if(a==='select')return refresh(k);
  if(a==='pick'){
    const [kind,field]=k.split(':'),{path}=await api('pick',{kind});if(path)$(field).value=path;
  }else if(a==='scan'){
    note('正在扫描…');found=await api('scan',{path:$('scan').value});
    $('found').innerHTML=(found.length>1?btn('registerAll',`全部添加（${found.length}）`):'')+found.map((v,i)=>row(v.name,v.path,btn('register','添加',i))).join('');
    note(found.length?`找到 ${found.length} 个未登记版本`:'没有找到未登记的版本。请选择包含 Degrees of Lewdity.html 的目录。');
  }else if(a==='registerAll'){
    if(!confirm(`登记这 ${found.length} 个目录？不会移动或改写游戏文件。`))return;
    let count=0;
    try{for(const item of found){await api('register',{path:item.path});count++;}}
    finally{await refresh();}
    note(`已登记 ${count} 个版本`);
  }else if(a==='register'){
    const v=await api('register',{path:found[k].path});await refresh(v.id);
  }else if(a==='catalog'){
    note('正在获取 GitHub 发行目录…');$('releases').innerHTML='';
    const rels=await api('catalog',{source:$('source').value});note();
    $('releases').innerHTML=rels.map((r,i)=>`<details ${i?'':'open'}><summary>${esc(r.tag)}　${esc(r.published.slice(0,10))}</summary>${r.assets.map(x=>row(x.label+' · '+size(x.size),x.name,btn('online','下载安装',x.token))).join('')}</details>`).join('')||'<p>暂无可用安装包。</p>';
  }else if(a==='online'||a==='zip')return install(a==='online'?{token:k}:{path:$('zip').value});
  else if(a==='launch'){await api('launch',{id});await refresh(id);note('已向浏览器发送启动请求。游戏期间请保留后台服务。');}
  else if(a==='rename'){await api('rename',{id,name:$('alias').value});await refresh(id);}
  else if(a==='forget'){
    if(!confirm('只从列表移除？保留所有文件和端口，重新添加同一目录可找回存档。'))return;
    await api('forget',{id});await refresh();
  }else if(a==='mod'||a==='modInstall'){
    const [action,mid]=k.split(':');if(action==='remove'&&!confirm('停用并隐藏该包？原文件保留，可通过导入 ZIP 再次添加。'))return;
    await api('mod',a==='mod'?{id,action,mid}:{id,action:'install',path:$('modInstall').value});await show(page);note('模组清单已更新，请重启游戏。');
  }else if(a==='backup'||a==='restore'||a==='importSave'){
    let msg;
    if(a==='importSave'){await api('importSave',{path:$('importSave').value});msg='文件已归档。';}
    if(a==='backup'){const b=await backup(id);msg=`已备份 ${b.count} 个槽位。`;}
    if(a==='restore'){
      if(!confirm(`请先关闭游戏。将替换「${current.name}」中全部槽位，替换前自动备份当前数据。是否继续？`))return;
      const snapshot=await api('restore',{id,key:k});
      await backup(id);
      const result=await bridge(id,'write',snapshot);
      msg=`已写入 ${result.count} 个槽位，原数据另有快照。请重新启动游戏核对。`;
    }
    await show('saves');note(msg);
  }else if(a==='saveSettings'){
    await api('settings',{window_size:$('win').value,mirrors:$('mirrors').value});await refresh(id,'settings');note('设置已保存。');
  }else if(a==='quit'&&confirm('确认已关闭游戏？退出后将停止所有版本的本地服务。')){
    await api('quit');document.body.textContent='服务已退出，可以关闭窗口。';
  }
}
document.addEventListener('click',async e=>{
  const b=e.target.closest('button[data-action]');if(!b||busy)return;
  busy=true;note();b.disabled=true;
  try{await act(b.dataset.action,b.dataset.key||'');}catch(err){note(err.message,true);}
  finally{busy=false;b.disabled=b.id==='play'&&!current?.exists;}
});
document.addEventListener('change',e=>{if(e.target.id==='source')$('releases').innerHTML='';});
$('tabs').insertAdjacentHTML('beforeend',btn('market','在线资源'));
refresh().catch(err=>note(err.message,true));

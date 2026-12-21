//! Isolated DoL origins. The external WebViews never need native commands.
pub(crate) mod studio;
mod conflicts;
use anyhow::{anyhow, bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use parking_lot::Mutex;
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet}, fs::{self, File, OpenOptions},
    io::{Cursor, Read, Seek, Write}, path::{Path, PathBuf},
    sync::{mpsc, Arc, LazyLock}, thread, time::Duration,
};
#[cfg(not(target_os="android"))]
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
#[cfg(target_os="android")]
use crate::android::AppHandle;
use tiny_http::{Header, Method, Request, Response, Server};
use uuid::Uuid;

const GAME: &str = "Degrees of Lewdity.html";
const MAX_SAVE: usize = 64 << 20;
static MODS: Mutex<()> = Mutex::new(());
static WINDOWS: Mutex<()> = Mutex::new(());
static SERVERS: LazyLock<Mutex<HashMap<u16, (String, PathBuf)>>> = LazyLock::new(Default::default);
fn uid() -> String { Uuid::new_v4().simple().to_string() }
fn text<'a>(v: &'a V, k:&str) -> Result<&'a str> {
    v[k].as_str().filter(|x| !x.is_empty()).ok_or_else(||anyhow!("缺少参数 {k}"))
}
fn digest(b: &[u8]) -> String { hex::encode(Sha256::digest(b)) }
fn id(v:&V) -> Result<&str> {
    let s=text(v,"id")?;
    ensure!(s.len()<=100 && s.bytes().all(|c| c.is_ascii_alphanumeric()||c==b'-'||c==b'_'),"无效版本编号");
    Ok(s)
}
fn linked(p:&Path) -> bool {
    let Ok(m)=fs::symlink_metadata(p) else {return true};
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {return true}
    }
    m.is_symlink()
}
fn dir(root:&Path,name:&str) -> Result<PathBuf> {
    let path=root.join(name);
    fs::create_dir_all(&path)?;
    ensure!(!linked(&path) && path.is_dir(),"目录不能是链接");
    Ok(path)
}
fn limited(p:&Path,n:usize)->Result<Vec<u8>> {
    ensure!(!linked(p) && p.is_file(),"不是普通文件");
    let mut b=vec![];
    File::open(p)?.take(n as u64+1).read_to_end(&mut b)?;
    ensure!(b.len()<=n,"文件超过大小限制");
    Ok(b)
}
fn create(p:&Path,bytes:&[u8])->Result<()> {
    let mut f=OpenOptions::new().write(true).create_new(true).open(p)?;
    f.write_all(bytes)?; f.sync_all()?; Ok(())
}
fn library(v:&V)->Result<PathBuf>{dir(&dir(crate::data(),"mod-library")?,id(v)?)}
fn state(v:&V)->Result<V>{
    let p=library(v)?.join("order.json");
    if !p.try_exists()? {return Ok(json!({"order":[],"enabled":[],"hidden":[]}))}
    let s:V=serde_json::from_slice(&limited(&p,4<<20)?)?;
    for k in ["order","enabled","hidden"] {ensure!(s[k].is_array(),"损坏的模组配置");}
    Ok(s)
}
fn commit(v:&V,s:&V)->Result<()> {
    let folder=library(v)?; let tmp=folder.join(uid());
    create(&tmp,&serde_json::to_vec(s)?)?;
    fs::rename(tmp,folder.join("order.json"))?; Ok(())
}
fn keys(s:&V,key:&str)->Vec<String>{
    s[key].as_array().into_iter().flatten().filter_map(|x|x.as_str().map(str::to_owned)).collect()
}
type Package=(String,PathBuf,bool);
fn list(v:&V,s:&V)->Result<Vec<Package>> {
    let root=Path::new(text(v,"path")?);
    let mut by_id=HashMap::new();
    let mut order=keys(s,"order"); let enabled=keys(s,"enabled"); let hidden=keys(s,"hidden");
    for folder in [root.join("Mod"),root.join("mods"),library(v)?.join("packages")] {
        if linked(&folder)||!folder.is_dir(){continue}
        let mut paths:Vec<_>=fs::read_dir(folder)?.flatten().map(|d|d.path()).collect(); paths.sort();
        for path in paths {
            if !path.extension().is_some_and(|x|x.eq_ignore_ascii_case("zip")) || linked(&path) || !path.is_file(){continue}
            let mid=digest(path.to_string_lossy().to_lowercase().as_bytes())[..24].to_owned();
            if !hidden.contains(&mid){order.push(mid.clone());by_id.insert(mid,path);}
        }
    }
    Ok(order.into_iter().filter_map(|k|by_id.remove(&k).map(|p|{let on=enabled.contains(&k);(k,p,on)})).collect())
}
pub fn files(v:&V)->Vec<Package>{let _g=MODS.lock();state(v).and_then(|s|list(v,&s)).unwrap_or_default()}

// Some boot.json files have comments and trailing commas; leave quoted strings intact.
fn metadata(bytes:&[u8])->Result<V>{
    let raw=bytes.strip_prefix(&[239,187,191]).unwrap_or(bytes);
    if let Ok(v)=serde_json::from_slice(raw){return Ok(v)}
    let mut out=Vec::new();let mut i=0;let mut quoted=false;
    while i<raw.len(){
        let b=raw[i];i+=1;
        if quoted && b==b'\\' && i<raw.len(){out.push(b);out.push(raw[i]);i+=1;continue}
        if b==b'"'{quoted=!quoted;}
        if !quoted && b==b'/' {
            if raw.get(i)==Some(&b'/'){while i<raw.len() && raw[i]!=b'\n'{i+=1}continue}
            if raw.get(i)==Some(&b'*'){i+=1;while i+1<raw.len()&&&raw[i..i+2]!=b"*/"{i+=1} i+=2;continue}
        }
        if !quoted && (b==b'}'||b==b']') {
            while out.last().is_some_and(u8::is_ascii_whitespace){out.pop();}
            if out.last()==Some(&b','){out.pop();}
        }
        out.push(b);
    }
    Ok(serde_json::from_slice(&out)?)
}
pub fn boot<R:Read+Seek>(reader:R)->Result<V>{
    let mut z=zip::ZipArchive::new(reader)?;
    let mut f=z.by_name("boot.json").context("模组根目录缺少 boot.json")?;
    ensure!(f.size()<=4<<20,"模组信息过大");
    let mut bytes=vec![];(&mut f).take((4<<20)+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len()<=4<<20,"模组信息过大");
    let b=metadata(&bytes)?;text(&b,"name")?;Ok(b)
}
fn info(b:&V,file:&str)->V {
    static VIS:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r"(?i)美化|特写|外观|beauty|beautif|imagepack|hikari|besc|goose|sakura.ui|combat.?sprite|\bucb\b|au(?:androgynous|female|male)|inuno|clothesicon|litterpc|npc.avatar|dolgameui|angelhalos|nailart|specialpose|dynamicest|neoui").unwrap());
    let name=b["name"].as_str().unwrap_or(file);
    let aliases:Vec<_>=b["alias"].as_array().into_iter().flatten()
        .filter_map(V::as_str).filter(|s|!s.trim().is_empty()).collect();
    json!({"_boot":{"imgFileList":b["imgFileList"],"conflicts":b["conflicts"],"conflictInfo":b["conflictInfo"],"dependenceInfo":b["dependenceInfo"]},"name":name,"alias":aliases,"version":b["version"].as_str().unwrap_or("?"),"beauty":VIS.is_match(&format!("{} {} {}",name,file,b["nickName"]))})
}

// ModLoader resolves dependencies through nameRefWithAlias, not display nickNames.
#[derive(Default)]
struct Providers {
    versions: HashMap<String,String>,
    aliases: HashMap<String,String>,
}
impl Providers {
    fn add(&mut self, item:&V) {
        let Some(name)=item["name"].as_str() else {return};
        let ver=item["version"].as_str().unwrap_or("?");
        if self.versions.insert(name.into(),ver.into()).is_some() {
            self.aliases.retain(|_,owner|owner!=name);
        }
        for alias in item["alias"].as_array().into_iter().flatten().filter_map(V::as_str) {
            self.aliases.insert(alias.into(),name.into());
        }
    }
    fn get(&self,name:&str)->Option<&str> {
        self.versions.get(name).or_else(||self.versions.get(self.aliases.get(name)?)).map(String::as_str)
    }
}

// Only evaluate plain numeric ranges understood here. Unknown syntax is not a missing mod.
fn matches_version(got:&str,need:&str)->Option<bool> {
    fn parse(v:&str)->Option<Vec<u64>> {
        v.split('.').map(|part|part.parse().ok()).collect()
    }
    let mut current=parse(got)?;
    let need=need.trim();
    let op=[">=","<=","^","=",">","<"].into_iter().find(|op|need.starts_with(op)).unwrap_or("");
    let mut required=parse(need[op.len()..].trim())?;
    let len=current.len().max(required.len()).max(2);
    current.resize(len,0);required.resize(len,0);
    Some(match op {
        // InfiniteSemVer uses the next minor as the upper bound when the major is zero.
        "^"=>current>=required && current[0]==required[0] && (required[0]!=0 || current[1]==required[1]),
        ">="=>current>=required,"<="=>current<=required,">"=>current>required,"<"=>current<required,
        _=>current==required,
    })
}
fn embedded(v:&V)->Result<Vec<V>> {
    let path=Path::new(text(v,"path")?).join(GAME);
    if !path.is_file(){return Ok(vec![])}
    let raw=limited(&path,512<<20)?;
    let pat=regex::bytes::Regex::new(r"window\.modDataValueZipList\s*=\s*\[")?;
    let Some(start)=pat.find(&raw) else {return Ok(vec![])};
    let parts=raw[start.end()..].split(|b|*b==b']').next().unwrap_or_default();
    Ok(parts.split(|b|*b==b'"'||*b==b'\'').filter(|p|p.starts_with(b"UEs")).take(512)
        .filter_map(|p|boot(Cursor::new(STANDARD.decode(p).ok()?)).ok()).map(|b|info(&b,"")).collect())
}
// The switcher's 0.5.x registration script requires maplebirch, but its
// dependenceInfo only lists ModLoader and BeautySelectorAddon.
fn switcher_note(item:&V,active:&Providers)->Option<String>{
    if item["name"]!="DoL BSA Beauty Switcher" || !matches!(item["version"].as_str(),Some("0.5"|"0.5.1")){return None;}
    match active.versions.get("maplebirch") {
        None=>Some("美化切換入口需要枫桦框架（maplebirch）。请在模组市场安装并启用匹配游戏版本的框架，建议排在切换器之前，再重新启动游戏。".into()),
        Some(ver) if matches_version(ver,">=3.0.15")==Some(false)=>Some(format!("美化切換需要 maplebirch ≥ 3.0.15，当前 {ver}")),
        _=>None,
    }
}
fn inspect(v:&V)->Result<V>{
    let packages={let _g=MODS.lock(); list(v,&state(v)?)?};
    let mut warnings=vec![];
    if v["has_modloader"]!=true {warnings.push("未检测到 ModLoader，外部模组可能不会生效。".to_string())}
    let mut built=embedded(v).unwrap_or_else(|e|{warnings.push(format!("内嵌包读取失败：{e}"));vec![]});
    let mut active=Providers::default();
    for item in &built {active.add(item);}
    let mut items=vec![];
    for (mid,path,enabled) in packages {
        let file=path.file_name().unwrap_or_default().to_string_lossy();
        let b=File::open(&path).ok().and_then(|f|boot(f).ok()).unwrap_or(V::Null);
        let mut item=info(&b,&file);let mut notes:Vec<String>=vec![];
        if b.is_null(){notes.push("缺少有效的根目录 boot.json，不能启用".into())}
        if !enabled{item.as_object_mut().unwrap().remove("_boot");}
        for dep in b["dependenceInfo"].as_array().into_iter().flatten(){
            if conflicts::is_exclusion(dep){continue;}
            let Some(n)=dep["modName"].as_str() else {continue};
            if matches!(n,"ModLoader"|"Game"|"SugarCube"){continue}
            let need=dep["version"].as_str().unwrap_or("*");
            let ver=if n=="GameVersion"{v["game_version"].as_str()}else{active.get(n)};
            match ver {
                None=>notes.push(format!("前置未识别：{n} {need}")),
                Some(got) if matches_version(got,need)==Some(false)=>notes.push(format!("{n} 要求 {need}，当前 {got}")),
                _=>{}
            }
        }
        if enabled && !b.is_null(){active.add(&item);}
        item["id"]=json!(mid);item["file"]=json!(file);item["enabled"]=json!(enabled);item["warnings"]=json!(notes);item["valid"]=json!(!b.is_null());
        items.push(item);
    }
    // Menu registration runs at ModLoaderLoadEnd, after all enabled packages.
    for item in &mut items {
        if let Some(note)=switcher_note(item,&active) {
            if let Some(notes)=item["warnings"].as_array_mut(){notes.push(json!(note));}
        }
    }
    conflicts::annotate(&mut items,&mut built);
    Ok(json!({"items":items,"embedded":built,"warnings":warnings}))
}
pub fn install(v:&V,path:&Path)->Result<String>{
    ensure!(path.extension().is_some_and(|x|x.eq_ignore_ascii_case("zip")),"请选择 ZIP 模组");
    let bytes=limited(path,256<<20)?;boot(Cursor::new(&bytes))?;
    let _g=MODS.lock();let folder=dir(&library(v)?,"packages")?;
    let hash=digest(&bytes);
    let stem:String=path.file_stem().unwrap_or_default().to_string_lossy().chars().take(84).collect();
    let dest=folder.join(format!("{}-{stem}.zip",&hash[..16]));
    if !dest.try_exists()?{let tmp=folder.join(uid());create(&tmp,&bytes)?;fs::rename(tmp,&dest)?;}
    ensure!(digest(&limited(&dest,256<<20)?)==hash,"已存在不同内容的同名文件");
    let mid=digest(dest.to_string_lossy().to_lowercase().as_bytes())[..24].to_string();
    let mut s=state(v)?;s["hidden"]=json!(keys(&s,"hidden").into_iter().filter(|x|x!=&mid).collect::<Vec<_>>());commit(v,&s)?;Ok(mid)
}

// Only the explicitly requested CHS bundle may enable its two verified components.
// Resolve both first, then commit a single order change. Preserve all unrelated settings.
pub fn activate_chs(v:&V, parts:&[(String,String,String)])->Result<()> {
    ensure!(v["source"]=="chs" && parts.len()==2,"仅支持汉化组双组件");
    let _g=MODS.lock();
    let mut s=state(v)?;
    let packages=list(v,&s)?;
    let mut enabled=keys(&s,"enabled");
    let mut first=Vec::new();
    for ((mid,expected,name),required) in parts.iter().zip(["ModI18N","GameOriginalImagePack"]) {
        ensure!(name==required,"汉化组件不匹配");
        let (_,path,_)=packages.iter().find(|x|&x.0==mid).context("下载期间模组已被移除")?;
        let raw=limited(path,256<<20)?;
        ensure!(digest(&raw)==*expected && boot(Cursor::new(raw))?["name"]==required,"{required} 文件校验失败");
        for (other,p,on) in &packages {
            if *on && other!=mid && File::open(p).ok().and_then(|f|boot(f).ok()).is_some_and(|b|b["name"]==required) {
                bail!("存在另一个已启用的 {required}，请先在模组管理中核对并停用冲突包");
            }
        }
        first.push(mid.clone());
        if !enabled.contains(mid){enabled.push(mid.clone());}
    }
    let mut order=first.clone();
    order.extend(packages.into_iter().map(|p|p.0).filter(|mid|!first.contains(mid)));
    s["order"]=json!(order);s["enabled"]=json!(enabled);
    commit(v,&s)
}
fn change(v:&V,b:&V)->Result<V>{
    let action=text(b,"action")?;
    if action=="install" {let path=choose(b,"zip")?;return Ok(json!({"mid":install(v,&path)?}))}
    let _g=MODS.lock();let mut s=state(v)?;let pkgs=list(v,&s)?;
    let mut order:Vec<_>=pkgs.iter().map(|x|x.0.clone()).collect();
    if action=="order"{
        let new=keys(b,"order");
        ensure!(new.len()==order.len() && new.iter().collect::<HashSet<_>>()==order.iter().collect(),"模组列表已变化，请刷新");order=new;
    }else{
        let mid=text(b,"mid")?;let i=order.iter().position(|x|x==mid).context("模组不存在")?;
        let mut enabled=keys(&s,"enabled");
        match action {
            "enable"=>{boot(File::open(&pkgs[i].1)?)?;if !pkgs[i].2{enabled.push(mid.into())}},
            "disable"|"remove"=>{enabled.retain(|x|x!=mid);if action=="remove"{let mut h=keys(&s,"hidden"); h.push(mid.into());s["hidden"]=json!(h);}},
            "up"=>order.swap(i,i.saturating_sub(1)),
            "down"=>order.swap(i,(i+1).min(pkgs.len()-1)),
            _=>bail!("未知模组操作")
        }
        s["enabled"]=json!(enabled);
    }
    s["order"]=json!(order);commit(v,&s)?; Ok(V::Null)
}

fn safe_path(root:&Path,rel:&str)->Result<PathBuf>{
    let rel=if rel.is_empty(){GAME}else{rel};
    ensure!(rel==GAME || ["img/","audio/","fonts/","css/","js/"].iter().any(|x|rel.starts_with(*x)),"禁止访问");
    let mut p=root.to_owned();
    for part in rel.split('/') {
        ensure!(!part.is_empty() && !part.ends_with(['.',' ']) && !part.contains([':', '\\', '\0']),"无效路径");
        p.push(part);ensure!(!linked(&p),"不允许链接");
    }
    ensure!(p.is_file() && p.canonicalize()?.starts_with(root.canonicalize()?),"无效资源"); Ok(p)
}
fn header(name:&str,value:&str)->Header{Header::from_bytes(name.as_bytes(),value.as_bytes()).unwrap()}
fn reply<R:Read>(req:Request,r:Response<R>,mime:&str){
    let _=req.respond(r.with_header(header("Content-Type",mime)).with_header(header("X-Content-Type-Options","nosniff"))
        .with_header(header("Cache-Control","no-store")).with_header(header("Referrer-Policy","no-referrer"))
        .with_header(header("Cross-Origin-Resource-Policy","same-origin")).with_header(header("X-Frame-Options","DENY")));
}
fn reject(req:Request){let _=req.respond(Response::empty(404));}
// DOLI uses plain <img src> instead of the game's image hook. Resolve only
// these UI icons, never arbitrary ZIP contents. A real on-disk file wins.
fn icon_from_pack(path:&Path,candidates:&[&str])->Option<Vec<u8>> {
    let mut archive=zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let boot={
        let entry=archive.by_name("boot.json").ok()?;
        if entry.size()>4<<20{return None;}
        let mut raw=Vec::new();entry.take((4<<20)+1).read_to_end(&mut raw).ok()?;
        if raw.len()>4<<20{return None;}
        metadata(&raw).ok()?
    };
    if boot["name"]!="GameOriginalImagePack" {return None;}
    let entries=boot["imgFileList"].as_array()?;
    for &key in candidates {
        if !entries.iter().any(|e|e==key){continue;}
        let Ok(icon)=archive.by_name(key) else {continue};
        let size=icon.size();if size>262144{continue;}
        let mut bytes=Vec::new();icon.take(size+1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64==size && bytes.starts_with(b"\x89PNG\r\n\x1a\n"){return Some(bytes);}
    }
    None
}
fn ui_icon(v:&V,rel:&str)->Option<Vec<u8>> {
    let candidates:&[&str]=match rel {
        "img/ui/sym_awareness.png"=>&["img/ui/sym_awareness.png","img/ui/sym-awareness.png"],
        "img/ui/sym-awareness.png"=>&["img/ui/sym-awareness.png"],
        "img/ui/options.png"=>&["img/ui/options.png"],
        _=>return None,
    };
    files(v).into_iter().rev().filter(|(_,_,enabled)|*enabled)
        .find_map(|(_,p,_)|icon_from_pack(&p,candidates))
}
fn serve(v:&V,host:&str,req:Request){
    if !req.headers().iter().any(|h|h.field.equiv("Host")&&h.value.as_str()==host){return reject(req)}
    let Some(rel)=req.url().split('?').next().and_then(|r|r.strip_prefix('/')).and_then(|r|percent_encoding::percent_decode_str(r).decode_utf8().ok()).map(|r|r.into_owned()) else{return reject(req)};
    if rel.starts_with("_snapshot/") {return callback(req,host,&rel)}
    if !matches!(req.method(),Method::Get|Method::Head){return reject(req)}
    // An imported Cordova page runs as a web game. Never expose the APK's
    // native bridge or plugins; the host handles file selection and downloads.
    #[cfg(target_os="android")]
    if matches!(rel.as_str(), "cordova.js" | "custom_cordova_additions.js") {
        return reply(req,Response::from_string("/* browser mode */"),"text/javascript");
    }
    if rel.starts_with("img/"){if let Some(png)=studio::overlay(v,&rel){return reply(req,Response::from_data(png),"image/png")}}
    if rel=="mods/studio.zip"{return match studio::package(v){Some(data)=>reply(req,Response::from_data(data),"application/zip"),None=>reject(req)}}
    let path=if rel=="modList.json" || rel.starts_with("mods/"){
        let active=files(v).into_iter().filter(|x|x.2).map(|(k,p,_)|(format!("mods/{k}.zip"),p));
        if rel=="modList.json"{let mut names:Vec<_>=active.map(|x|x.0).collect();if studio::active(v){names.push("mods/studio.zip".to_string());}return reply(req,Response::from_string(json!(names).to_string()),"application/json")}
        active.filter(|(k,_)|*k==rel).map(|x|x.1).next()
    }else{
        let root=Path::new(v["path"].as_str().unwrap_or(""));
        safe_path(root,&rel).ok().or_else(|| {
            if rel=="img/ui/sym_awareness.png"{safe_path(root,"img/ui/sym-awareness.png").ok()}else{None}
        })
    };
    let Some(p)=path else{
        if let Some(icon)=ui_icon(v,&rel){return reply(req,Response::from_data(icon),"image/png");}
        return reject(req)
    };
    let Ok(f)=File::open(&p) else{return reject(req)};
    let mime=mime_guess::from_path(&p).first_or_octet_stream();reply(req,Response::from_file(f),mime.as_ref());
}
pub(crate) fn origin(v:&V)->Result<String>{
    let port=u16::try_from(v["port"].as_u64().context("无版本端口")?)?;ensure!(port>=1024,"无效端口");
    let host=format!("127.0.0.1:{port}");let url=format!("http://{host}/");
    let identity=(id(v)?.to_owned(),PathBuf::from(text(v,"path")?));
    ensure!(identity.1.is_absolute(),"不是绝对路径");
    let mut all=SERVERS.lock();
    if let Some(old)=all.get(&port){ensure!(old==&identity,"该端口已对应另一游戏，请重启启动器");return Ok(url)}
    let srv=Arc::new(Server::http(host.as_str()).map_err(|e|anyhow!("端口 {port} 不可用，未更换存档位置：{e}"))?);
    for _ in 0..4 {
        let (server,v,host)=(srv.clone(),v.clone(),host.clone());
        thread::spawn(move||{for req in server.incoming_requests(){serve(&v,&host,req)}});
    }
    all.insert(port,identity); Ok(url)
}
#[cfg(target_os="android")]
fn launch(_: &AppHandle, v:&V)->Result<V>{
    safe_path(Path::new(text(v,"path")?),GAME).context("找不到游戏入口")?;
    Ok(json!({"url":origin(v)?}))
}
#[cfg(not(target_os="android"))]
fn profile(v:&V)->Result<PathBuf>{dir(&dir(crate::data(),"game-profiles")?,id(v)?)}
#[cfg(not(target_os="android"))]
fn launch(app:&AppHandle,v:&V)->Result<V>{
    let label=format!("game-{}",id(v)?);
    if let Some(window)=app.get_webview_window(&label){window.unminimize()?;window.set_focus()?;return Ok(V::Null)}
    safe_path(Path::new(text(v,"path")?),GAME).context("找不到游戏入口")?;
    let url=url::Url::parse(&origin(v)?)?;let allowed=url.origin();
    let size=crate::setting(&crate::db()?,"size","1440,900")?;
    let (width,height)=crate::window_size(&size)?;
    WebviewWindowBuilder::new(app,label,WebviewUrl::External(url)).title(v["name"].as_str().unwrap_or("DoL"))
        .inner_size(width,height).data_directory(profile(v)?).disable_drag_drop_handler()
        .on_navigation(move |u|u.scheme()=="http"&&u.origin()==allowed).build()?;
    Ok(V::Null)
}

// A single hidden, same-origin page can return one result to its waiting native
// caller. This is not an IPC command endpoint. No request selects a disk path.
struct Session {host:String, payload:Vec<u8>, tx:mpsc::Sender<Vec<u8>>}
static SESSION: Mutex<Option<(String,Session)>>=Mutex::new(None);
const BRIDGE:&str=r#"<!doctype html><meta charset='utf-8'><script>
const stores=['saves','details'];
function check(x){
 if(x===null||['boolean','string'].includes(typeof x)||Number.isFinite(x))return;
 if(typeof x!=='object'||(!Array.isArray(x)&&Object.getPrototypeOf(x)!==Object.prototype))throw Error('无法无损导出非 JSON 存档');
 if(Array.isArray(x)&&x.length!==Object.keys(x).length)throw Error('不支持稀疏数组');
 Object.values(x).forEach(check);
}
async function run(){
 const res=await fetch(location.pathname+'/data');if(!res.ok)throw Error('快照会话已过期');
 const payload=await res.json();
 const db=await new Promise((ok,no)=>{const r=indexedDB.open('idb',1);r.onupgradeneeded=()=>stores.forEach(k=>r.result.createObjectStore(k,{keyPath:'slot'}));r.onerror=()=>no(r.error);r.onsuccess=()=>ok(r.result)});
 try{return await new Promise((ok,no)=>{
 const tx=db.transaction(stores,payload?'readwrite':'readonly');const reads={};
 tx.onabort=()=>no(tx.error||Error('槽位事务取消'));
 tx.oncomplete=()=>{try{const x=payload?{count:payload.saves.length}:{format:1,saves:reads.saves.result,details:reads.details.result};check(x);ok(x)}catch(e){no(e)}};
 try{for(const k of stores){const s=tx.objectStore(k);if(s.keyPath!=='slot')throw Error('存档结构不匹配');if(payload){s.clear();for(const r of payload[k])s.add(r)}else{reads[k]=s.getAll()}}}catch(e){tx.abort();no(e)}
 })}finally{db.close()}
}
function send(x){return fetch(location.pathname,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(x)})}
run().then(data=>send({data})).catch(e=>send({error:String(e)}));
</script>"#;
fn callback(mut req:Request,host:&str,rel:&str){
    let mut active=SESSION.lock();
    let Some((key,s))=active.as_ref() else{return reject(req)};
    if host!=s.host {return reject(req)}
    if req.method()==&Method::Get && rel==key {
        drop(active);
        return reply(req,Response::from_string(BRIDGE).with_header(header("Content-Security-Policy","default-src 'none'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")),"text/html; charset=utf-8")
    }
    if req.method()==&Method::Get && rel==format!("{key}/data") {
        let data=s.payload.clone();drop(active);
        return reply(req,Response::from_data(data),"application/json")
    }
    if req.method()!=&Method::Post || rel!=key || !req.headers().iter().any(|h|h.field.equiv("Origin")&&h.value.as_str()==format!("http://{host}")) || !req.body_length().is_some_and(|n|n<=MAX_SAVE){return reject(req)}
    let tx=s.tx.clone();*active=None;drop(active);
    let mut buf=vec![];
    if req.as_reader().take(MAX_SAVE as u64+1).read_to_end(&mut buf).is_err()||buf.len()>MAX_SAVE{return reject(req)}
    let _=req.respond(Response::empty(204));let _=tx.send(buf);
}
fn transact(app:&AppHandle,v:&V,payload:V)->Result<V>{
    let base=origin(v)?;let key=format!("_snapshot/{}",uid());let url=url::Url::parse(&format!("{base}{key}"))?;
    let (tx,rx)=mpsc::channel();
    #[cfg(not(target_os="android"))]
    let (allowed,folder)=(url.clone(),profile(v)?);
    *SESSION.lock()=Some((key,Session{host:base[7..base.len()-1].into(),payload:serde_json::to_vec(&payload)?,tx}));
    let result=(||->Result<V>{
        #[cfg(target_os="android")]
        app.show_snapshot(url.as_str())?;
        #[cfg(not(target_os="android"))]
        let win=WebviewWindowBuilder::new(app,format!("snapshot-{}",uid()),WebviewUrl::External(url))
            .data_directory(folder).visible(false).on_navigation(move|u|u==&allowed).build()?;
        let res=rx.recv_timeout(Duration::from_secs(35));
        #[cfg(not(target_os="android"))]
        let _=win.destroy();
        #[cfg(target_os="android")]
        app.close_snapshot()?;
        let mut response:V=serde_json::from_slice(&res.context("快照回传超时，结果未知，请核对后再操作")?)?;
        if let Some(e)=response["error"].as_str(){bail!("{e}")}
        Ok(response["data"].take())
    })();
    *SESSION.lock()=None;result
}
fn choose(b:&V,ext:&str)->Result<PathBuf>{
    #[cfg(target_os="android")]
    {crate::android::import_path(Path::new(text(b,"path")?),ext)}
    #[cfg(not(target_os="android"))]
    {
    if let Ok(p)=text(b,"path"){return Ok(PathBuf::from(p))}
    rfd::FileDialog::new().add_filter(ext,&[ext]).pick_file().context("未选择文件")
    }
}
fn backups()->Result<PathBuf>{dir(crate::data(),"backups")}
fn store(name:&str,vid:&str,kind:&str,count:usize,raw:&[u8])->Result<V>{
    let key=uid();let folder=backups()?.join(&key);fs::create_dir(&folder)?;
    let path=folder.join(if kind=="file"{"game.save"}else{"slots.json"});
    let sha=digest(raw);create(&path,raw)?;ensure!(digest(&limited(&path,MAX_SAVE)?)==sha,"快照回读校验失败");
    let meta=json!({"key":key,"name":name,"kind":kind,"version_id":vid,"count":count,"size":raw.len(),"sha256":sha,"created":chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()});
    create(&folder.join("meta.json"),&serde_json::to_vec(&meta)?)?;Ok(meta)
}
fn meta(key:&str)->Result<(PathBuf,V)>{
    ensure!(key.len()==32 && key.bytes().all(|b|b.is_ascii_hexdigit()),"无效备份编号");
    let folder=backups()?.join(key);ensure!(!linked(&folder),"备份路径非法");
    let m:V=serde_json::from_slice(&limited(&folder.join("meta.json"),64<<10)?)?;
    ensure!(m["key"]==key,"备份编号不符");Ok((folder,m))
}
fn verified(key:&str,kind:&str)->Result<Vec<u8>>{
    let (folder,m)=meta(key)?;ensure!(m["kind"]==kind,"备份类型不符");
    let bytes=limited(&folder.join(if kind=="file"{"game.save"}else{"slots.json"}),MAX_SAVE)?;
    ensure!(m["sha256"]==digest(&bytes),"快照摘要不匹配");Ok(bytes)
}
fn validate(s:&V)->Result<usize>{
    ensure!(s["format"]==1,"不支持的槽位格式");
    for name in ["saves","details"]{
        let rows=s[name].as_array().context("槽位不是数组")?;ensure!(rows.len()<=10000,"槽位过多");
        let mut seen=HashSet::new();
        for r in rows {let x=&r["slot"];ensure!((x.is_string()||x.is_i64()) && seen.insert(x.to_string()),"无效或重复槽位");}
    }
    Ok(s["saves"].as_array().unwrap().len())
}
fn snapshot(app:&AppHandle,v:&V)->Result<V>{
    let s=transact(app,v,V::Null)?;
    store(text(v,"name")?,id(v)?,"slots",validate(&s)?,&serde_json::to_vec(&s)?)
}
pub fn handle(app:&AppHandle,op:&str,b:&V)->Result<V>{
    match op {
        "backups"=>{
            let mut rows:Vec<_>=fs::read_dir(backups()?)?.flatten().filter_map(|entry|meta(&entry.file_name().to_string_lossy()).ok().map(|x|x.1)).collect();
            rows.sort_by(|a,b|b["created"].as_str().cmp(&a["created"].as_str()));return Ok(V::Array(rows))
        },
        "importSave"=>{
            let p=choose(b,"save")?;ensure!(p.extension().is_some_and(|e|e.eq_ignore_ascii_case("save")),"请选择 .save 文件");
            let bytes=limited(&p,8<<20)?;
            let s=std::str::from_utf8(&bytes)?.trim_start_matches('\u{feff}');
            ensure!(!s.trim().is_empty()&&s.bytes().all(|x|x.is_ascii_alphanumeric()||x.is_ascii_whitespace()||b"+/=".contains(&x)),"存档外层格式错误");
            return store(&p.file_name().unwrap_or_default().to_string_lossy(),"","file",1,&bytes)
        },
        "exportSave"=>{
            #[cfg(target_os="android")]
            {
                let key=text(b,"key")?;
                verified(key,"file")?;
                return Ok(json!({"path":meta(key)?.0.join("game.save")}));
            }
            #[cfg(not(target_os="android"))]
            {
            let raw=verified(text(b,"key")?,"file")?;
            let p=rfd::FileDialog::new().set_file_name("DoL.save").add_filter("存档",&["save"]).save_file().context("取消导出")?;
            ensure!(p.extension().is_some_and(|x|x.eq_ignore_ascii_case("save")),"仅限 .save 扩展名");
            create(&p,&raw).context("请另存为新文件，不覆盖已有存档")?;return Ok(json!({"path":p}))
            }
        },
        _=>{}
    }
    let v=crate::version(text(b,"id")?)?;
    match op {
        "mods"=>inspect(&v),"mod"=>change(&v,b),
        "launch"|"backup"|"restore"=>{
            let _g=WINDOWS.lock();
            if op=="launch"{return launch(app,&v)}
            #[cfg(not(target_os="android"))]
            ensure!(app.get_webview_window(&format!("game-{}",id(&v)?)).is_none(),"请先关闭当前版本游戏");
            if op=="backup"{return snapshot(app,&v)}
            let s:V=serde_json::from_slice(&verified(text(b,"key")?,"slots")?)?;
            let count=validate(&s)?;ensure!(count>0,"不能用空快照覆盖槽位");
            let previous=snapshot(app,&v)?;
            let result=transact(app,&v,s)?;ensure!(result["count"]==json!(count),"写入结果未知，请核对槽位");
            Ok(json!({"count":count,"previous":previous}))
        },
        _=>bail!("不支持的游戏操作")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn invalid_slots(){assert!(validate(&json!({"format":1,"saves":[{"slot":1},{"slot":1}],"details":[]})).is_err());}

    // Opt-in: capture only the portable, non-save data needed by the UI screenshot test.
    #[test]
    #[ignore = "requires isolated fixture directory and fresh output file"]
    fn preview_catalog() -> Result<()> {
        let root=PathBuf::from(std::env::var("DOL_PREVIEW_FIXTURES")?);
        let tmp=tempfile::tempdir()?;
        crate::init(tmp.path().join("library"))?;
        let v=crate::register(&root,"汉化组构建 · 0.5.12.13","chs","","std")?;
        let mut enabled=Vec::new();
        for entry in serde_json::from_slice::<Vec<String>>(&fs::read(root.join("packages.json"))?)? {
            ensure!(Path::new(&entry).file_name().and_then(|x|x.to_str())==Some(&entry),"非法文件名");
            let mid=install(&v,&root.join(entry))?;
            change(&v,&json!({"mid":mid,"action":"enable"}))?;
            enabled.push(mid);
        }
        change(&v,&json!({"action":"order","order":enabled}))?;
        let mods=inspect(&v)?;
        let market=crate::market::handle("market",&json!({"id":v["id"]}))?;
        let data=json!({"mods":mods,"market":market});
        eprintln!("catalog: {} rows, {} enabled, {} embedded",market["items"].as_array().unwrap().len(),enabled.len(),mods["embedded"].as_array().unwrap().len());
        create(&root.join("preview.json"),&serde_json::to_vec(&data)?)?;
        Ok(())
    }
    #[test]fn root_only(){assert!(safe_path(Path::new("."),"Cargo.toml").is_err());assert!(safe_path(Path::new("."),"img/../Cargo.toml").is_err());}
    #[test]fn boot_comments(){assert_eq!(metadata(br#"{"name":"https://example.org",/* test */}"#).unwrap()["name"],"https://example.org");}

    #[test]
    fn bsa_menu_needs_named_framework_not_display_alias(){
        let bsa=json!({"name":"DoL BSA Beauty Switcher","version":"0.5"});
        let mut active=Providers::default();
        active.add(&json!({"name":"BeautySelectorAddon","version":"2.9.0","alias":["maplebirch"]}));
        assert!(switcher_note(&bsa,&active).is_some());
        assert!(switcher_note(&json!({"name":"DOLI","version":"0.2.2"}),&active).is_none());
        active.add(&json!({"name":"maplebirch","version":"3.0.14"}));
        assert!(switcher_note(&bsa,&active).is_some());
        active.add(&json!({"name":"maplebirch","version":"5.6.1"}));
        assert!(switcher_note(&bsa,&active).is_none());
    }

    #[test]
    #[ignore = "requires DOL_TEST_PACK and DOL_TEST_BSA; run in a separate process"]
    fn doli_icon_http() -> Result<()> {
        let tmp=tempfile::tempdir()?;crate::init(tmp.path().join("db"))?;
        let root=tmp.path().join("game");fs::create_dir(&root)?;
        let port=std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let v=json!({"id":"icon_test","path":root,"port":port,"game_version":"0.5.12.13","has_modloader":true});
        let mid=install(&v,Path::new(&std::env::var("DOL_TEST_PACK")?))?;
        let bsa=install(&v,Path::new(&std::env::var("DOL_TEST_BSA")?))?;
        change(&v,&json!({"mid":bsa,"action":"enable"}))?;
        let report=inspect(&v)?;
        assert!(report["items"].as_array().unwrap().iter().any(|m|m["id"]==bsa && m["warnings"].to_string().contains("maplebirch")));
        let url=origin(&v)?;let client=reqwest::blocking::Client::builder().no_proxy().build()?;
        let get=|rel:&str|client.get(format!("{url}{rel}")).send();
        let float="img/ui/sym_awareness.png";
        assert_eq!(get(float)?.status(),404);
        change(&v,&json!({"mid":mid,"action":"enable"}))?;
        for (rel,expected) in [(float,"09174aa53bc5785773c44c91dce125a0626f5fc3eef186fb3b289b7afda5b10b"),("img/ui/options.png","85c74840d8711df969f587b83ec0983eefc4e5d49ef1ca8315ee07f49c01f1fe")] {
            let r=get(rel)?;assert_eq!(r.status(),200);assert_eq!(r.headers()["content-type"],"image/png");
            let bytes=r.bytes()?;assert_eq!(digest(&bytes),expected);eprintln!("GET {rel}: 200 image/png {} bytes, SHA-256 {expected}",bytes.len());
        }
        assert_eq!(get("img/ui/boot.json")?.status(),404);
        assert_eq!(get("img/ui/other.png")?.status(),404);
        change(&v,&json!({"mid":mid,"action":"disable"}))?;
        assert_eq!(get(float)?.status(),404);
        fs::create_dir_all(root.join("img/ui"))?;fs::write(root.join(float),b"existing")?;
        change(&v,&json!({"mid":mid,"action":"enable"}))?;
        assert_eq!(&get(float)?.bytes()?[..],b"existing");
        Ok(())
    }

    #[test]
    fn dependency_aliases_follow_enabled_providers() {
        let mut providers=Providers::default();
        let hook=info(&json!({"name":"ModLoader DoL ImageLoaderHook","version":"2.101.0",
            "alias":["ImageLoaderHook","ImageLoaderHookCore"],"nickName":"显示名称"}),"");
        assert_eq!(providers.get("ImageLoaderHook"),None);
        providers.add(&hook);
        for name in ["ImageLoaderHook","ImageLoaderHookCore","ModLoader DoL ImageLoaderHook"] {
            assert_eq!(providers.get(name),Some("2.101.0"));
        }
        assert_eq!(providers.get("显示名称"),None);
        assert_eq!(providers.get("LoaderHook"),None);
        providers.add(&info(&json!({"name":"ModLoader DoL ImageLoaderHook","version":"3.0.0"}),""));
        assert_eq!(providers.get("ImageLoaderHook"),None);
    }
    #[test]
    fn numeric_loader_constraints() {
        for (got,need,ok) in [("2.101.0","^2.100.0",true),("2.100.0","^2.100.0",true),
            ("2.99.9","^2.100.0",false),("3.0.0","^2.100.0",false),("1.3.0","^1.2.1",true),
            ("0.5.12.13","=0.5.12.13",true),("0.6.0","^0.5.6",false),("0.5.12.13",">=0.5.6",true)] {
            assert_eq!(matches_version(got,need),Some(ok));
        }
        assert_eq!(matches_version("2.101.0","^2.100.0 || =1.0.0"),None);
    }

    // Opt-in regression with local fixtures. Never write to the source library or profile.
    #[test]
    #[ignore = "requires DOL_TEST_HTML and DOL_TEST_PACK; run separately"]
    fn local_original_image_pack() -> Result<()> {
        let temp=tempfile::tempdir()?;
        crate::init(temp.path().join("isolated"))?;
        let root=temp.path().join("fixture");fs::create_dir(&root)?;
        fs::copy(std::env::var("DOL_TEST_HTML")?,root.join(GAME))?;
        let v=json!({"id":"test_images","path":root,"game_version":"0.5.12.13","has_modloader":true});
        let mid=install(&v,Path::new(&std::env::var("DOL_TEST_PACK")?))?;
        change(&v,&json!({"mid":mid,"action":"enable"}))?;
        let report=inspect(&v)?;
        let item=&report["items"][0];
        let hook=report["embedded"].as_array().unwrap().iter().find(|m|m["name"]=="ModLoader DoL ImageLoaderHook").context("missing hook fixture")?;
        eprintln!("embedded={} hook={} pack={}",report["embedded"].as_array().unwrap().len(),hook,item);
        assert_eq!(item["name"],"GameOriginalImagePack");
        assert_eq!(item["enabled"],true);
        assert_eq!(item["warnings"],json!([]));
        Ok(())
    }
}

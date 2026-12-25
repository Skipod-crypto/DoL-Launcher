#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod game;
mod market;

use anyhow::{anyhow, bail, ensure, Context, Result};
use chrono::Local;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{fs, io::Read, path::{Path,PathBuf}, sync::OnceLock, time::Duration};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

const TITLE: &str = concat!("DoL Launcher · v",env!("CARGO_PKG_VERSION"));
const HTML: &str = "Degrees of Lewdity.html";
static DATA: OnceLock<PathBuf> = OnceLock::new();
pub fn data() -> &'static Path { DATA.get().expect("storage initialized").as_path() }

fn db() -> Result<Connection> {
    let c=Connection::open(data().join("library.sqlite3"))?;
    c.busy_timeout(Duration::from_secs(8))?;
    Ok(c)
}
fn init(dir: PathBuf) -> Result<()> {
    fs::create_dir_all(&dir)?;
    DATA.set(dir).map_err(|_| anyhow!("已初始化"))?;
    db()?.execute_batch("PRAGMA journal_mode=WAL;
      CREATE TABLE IF NOT EXISTS games(id TEXT PRIMARY KEY, folder TEXT NOT NULL UNIQUE,
        port INTEGER NOT NULL UNIQUE, record TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0);
      CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY,v TEXT NOT NULL);")?;
    Ok(())
}
fn setting(c:&Connection,k:&str,default:&str)->Result<String>{
    Ok(c.query_row("SELECT v FROM settings WHERE k=?1",[k],|row|row.get(0)).optional()?.unwrap_or_else(||default.to_owned()))
}
fn set(c:&Connection,k:&str,v:&str)->Result<()>{
    c.execute("INSERT OR REPLACE INTO settings VALUES(?1,?2)",params![k,v])?;
    Ok(())
}
fn field<'a>(b:&'a Value,k:&str)->Result<&'a str>{
    b[k].as_str().map(str::trim).filter(|v|!v.is_empty()).ok_or_else(||anyhow!("缺少参数 {k}"))
}
fn directory(path:&Path)->Result<PathBuf>{
    let raw=path.to_string_lossy();
    ensure!(path.is_absolute() && raw.strip_prefix(r"\\?\").unwrap_or(&raw).as_bytes().get(1)==Some(&b':'),"请选择本地绝对路径");
    let dir=path.canonicalize().context("目录无法访问")?;
    let text=dir.to_string_lossy();
    let local=text.strip_prefix(r"\\?\").unwrap_or(&text);
    ensure!(local.as_bytes().get(1)==Some(&b':') && dir.is_dir(),"需要本地目录");
    Ok(PathBuf::from(local))
}
fn key(path:&Path)->String { path.to_string_lossy().to_lowercase() }
fn now()->String {Local::now().format("%Y-%m-%d %H:%M:%S").to_string()}
fn metadata(path:&Path)->Result<(String,bool)>{
    let html=path.join(HTML);
    ensure!(html.is_file()&&!html.is_symlink(),"未找到可用的 {HTML}");
    let mut file=fs::File::open(&html)?;
    let re=Regex::new(r#"(?i)(?:StartConfig\s*\.\s*version\s*=|["']?version["']?\s*:)\s*["'](0\.\d+\.\d+\.\d+)"#)?;
    let mut buf=vec![0;1024*1024+256];
    let (mut ver,mut loader,mut keep)=(String::new(),false,0);
    loop {
        let n=file.read(&mut buf[keep..])?;
        if n==0 {break;}
        let text=String::from_utf8_lossy(&buf[..keep+n]);
        loader |= text.contains("modDataValueZipList") || text.contains("ModLoader");
        if ver.is_empty(){if let Some(m)=re.captures(&text){ver=m[1].to_owned();}}
        if loader && !ver.is_empty(){break;}
        let end=keep+n;
        keep=end.min(256);
        buf.copy_within(end-keep..end,0);
    }
    if ver.is_empty(){
        if let Some(m)=Regex::new(r"\b0\.\d+\.\d+\.\d+\b")?.find(&path.to_string_lossy()){ver=m.as_str().into();}
    }
    Ok((ver,loader))
}
pub fn register(path:&Path,name:&str,source:&str,tag:&str,variant:&str)->Result<Value>{
    register_prepared(path,name,source,tag,variant,|_| Ok(()))
}
fn register_prepared(path:&Path,name:&str,source:&str,tag:&str,variant:&str,prepare:impl FnOnce(&Value)->Result<()>)->Result<Value>{
    let path=directory(path)?;
    let (ver,loader)=metadata(&path)?;
    let mut c=db()?;
    let tx=c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let folder=key(&path);
    let prev:Option<String>=tx.query_row("SELECT record FROM games WHERE folder=?1",[&folder],|r|r.get(0)).optional()?;
    let mut item=if let Some(s)=prev { serde_json::from_str(&s)? } else {
        let port:u32=tx.query_row("SELECT COALESCE(MAX(port),24999)+1 FROM games",[],|r|r.get(0))?;
        ensure!(port<65536,"端口分配已满");
        json!({"id":Uuid::new_v4().simple().to_string(),"port":port,"name":name,"source":source,
            "tag":tag,"variant":variant,"installed_at":now(),"last_played":""})
    };
    item["path"]=json!(path);item["game_version"]=json!(ver);item["has_modloader"]=json!(loader);item["exists"]=json!(true);
    prepare(&item)?;
    tx.execute("INSERT INTO games(id,folder,port,record) VALUES(?1,?2,?3,?4) ON CONFLICT(folder) DO UPDATE SET hidden=0,record=excluded.record",
        params![item["id"].as_str(),folder,item["port"].as_u64(),item.to_string()])?;
    tx.commit()?;
    Ok(item)
}
fn lookup(c:&Connection,id:&str)->Result<Value>{
    let s:String=c.query_row("SELECT record FROM games WHERE id=?1 AND hidden=0",[id],|r|r.get(0)).context("版本未登记或已移出")?;
    Ok(serde_json::from_str(&s)?)
}
pub fn version(id:&str)->Result<Value>{lookup(&db()?,id)}
fn library(c:&Connection)->Result<Vec<Value>>{
    let mut query=c.prepare("SELECT record FROM games WHERE hidden=0 ORDER BY port")?;
    let rows=query.query_map([],|row|row.get::<_,String>(0))?;
    let mut list=vec![];
    for row in rows {
        let mut item:Value=serde_json::from_str(&row?)?;
        item["exists"]=json!(Path::new(field(&item,"path")?).join(HTML).is_file());
        list.push(item);
    }
    Ok(list)
}
fn scan(root:&Path)->Result<Value>{
    use std::os::windows::fs::MetadataExt;
    let root=directory(root)?;
    let depth=if root.parent().is_none(){1}else{3};
    let known=library(&db()?)?.iter().map(|v|key(Path::new(v["path"].as_str().unwrap_or("")))).collect::<std::collections::HashSet<_>>();
    let mut todo=vec![(root,depth)];let mut found=vec![];
    while let Some((dir,d))=todo.pop(){
        if dir.join(HTML).is_file(){
            if !known.contains(&key(&dir)) {found.push(json!({"path":dir,"name":dir.file_name().unwrap_or_default().to_string_lossy()}));}
            continue;
        }
        if d>0 {if let Ok(it)=fs::read_dir(dir){for e in it.flatten(){
            if let Ok(m)=e.metadata(){if m.is_dir() && m.file_attributes()&0x400==0 {todo.push((e.path(),d-1));}}
        }}}
    }
    Ok(json!(found))
}
fn window_size(value:&str)->Result<(f64,f64)>{
    let (x,y)=value.split_once(',').context("窗口格式：1440,900")?;
    let (x,y)=(x.parse::<u16>()?,y.parse::<u16>()?);
    ensure!((640..=7680).contains(&x) && (480..=4320).contains(&y),"窗口尺寸范围为 640×480 至 7680×4320");
    Ok((x.into(),y.into()))
}
fn dispatch(app:&tauri::AppHandle,op:&str,b:&Value)->Result<Value>{
    match op {
        "state"=>{let c=db()?;Ok(json!({"versions":library(&c)?,"last_opened":setting(&c,"last","")?,
            "backup_dir":data().join("backups"),"edge":"Microsoft WebView2","version":concat!("v",env!("CARGO_PKG_VERSION")),
            "settings":{"window_size":setting(&c,"size","1440,900")?}}))},
        "scan"=>scan(Path::new(field(b,"path")?.trim_matches('"'))),
        "register"=>{let p=directory(Path::new(field(b,"path")?.trim_matches('"')))?;
            register(&p,&p.file_name().unwrap_or_default().to_string_lossy(),"external","","")},
        "settings"=>{let s=field(b,"window_size")?;window_size(s)?;set(&db()?,"size",s)?;Ok(Value::Null)},
        "pick"=>{let dialog=rfd::FileDialog::new();let path=match field(b,"kind")?{
            "folder"=>dialog.pick_folder(),"zip"=>dialog.add_filter("ZIP",&["zip"]).pick_file(),"mod"=>dialog.add_filter("ModLoader",&["zip","modpack"]).pick_file(),"save"=>dialog.add_filter("SAVE",&["save"]).pick_file(),_=>bail!("未知文件类型")};
            Ok(json!({"path":path.unwrap_or_default()}))},
        "openLink"=>bail!("此版本不提供外部资源跳转"),
        "rename"|"forget"|"launch"=>{
            let id=field(b,"id")?;
            let mut result=Value::Null;
            if op=="launch"{result=game::handle(app,op,b)?;}
            let mut c=db()?;let tx=c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let mut v=lookup(&tx,id)?;
            if op=="forget"{
                ensure!(!market::busy()&&app.get_webview_window(&format!("game-{id}")).is_none(),"请先关闭游戏并等待下载结束");
                tx.execute("UPDATE games SET hidden=1 WHERE id=?1",[id])?;
            }else{
                if op=="rename"{v["name"]=json!(field(b,"name")?.chars().take(160).collect::<String>());}
                else{v["last_played"]=json!(now());set(&tx,"last",id)?;}
                tx.execute("UPDATE games SET record=?1 WHERE id=?2",params![v.to_string(),id])?;
            }
            tx.commit()?;Ok(result)
        },
        "policyCheck"|"network_get"|"network_set"|"network_test"|
        "market"|"catalog"|"downloadMod"|"task"|"install"|"repairChs"=>market::handle(op,b),
        "studioList"|"studioRead"|"studioSave"|"studioRestore"=>game::studio::handle(op,b),
        "mods"|"mod"|"backups"|"backup"|"restore"|"importSave"|"exportSave"=>game::handle(app,op,b),
        _=>bail!("未知操作")
    }
}

fn trusted(u:&url::Url)->bool {matches!((u.scheme(),u.host_str()),("http"|"https",Some("tauri.localhost"))|("tauri",Some("localhost"))) && u.port().is_none()}

// The target is always the trusted caller, never a label supplied by the page.
fn window_action(window:&tauri::WebviewWindow,body:&Value)->Result<Value>{
    match field(body,"action")? {
        "isMaximized"=>return Ok(json!(window.is_maximized()?)),
        "minimize"=>window.minimize()?,
        "toggleMaximize"=>if window.is_maximized()? {window.unmaximize()?} else {window.maximize()?},
        "drag"=>window.start_dragging()?,
        "close"=>window.close()?, // Goes through CloseRequested, including the download guard.
        _=>bail!("未知窗口操作"),
    }
    Ok(Value::Null)
}

#[tauri::command]
async fn request(window:tauri::WebviewWindow,op:String,body:Value)->Result<Value,String>{
    if window.label()!="main" || !window.url().is_ok_and(|url|trusted(&url)){return Err("拒绝非管理窗口调用".into());}
    if op=="window" {return window_action(&window,&body).map_err(|e|format!("{e:#}"));}
    let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||dispatch(&app,&op,&body).map_err(|e|format!("{e:#}"))).await.map_err(|e|e.to_string())?
}
fn run()->Result<()>{
    let base=std::env::current_exe()?.parent().context("无法定位程序目录")?.join("data-alpha");
    init(base)?;
    let webview=data().join("webview");
    fs::create_dir_all(&webview)?;
    tauri::Builder::default().invoke_handler(tauri::generate_handler![request])
        .setup(move |app|{
            WebviewWindowBuilder::new(app,"main",WebviewUrl::App("index.html".into()))
                .data_directory(webview).disable_drag_drop_handler()
                .decorations(false).resizable(true).theme(Some(tauri::Theme::Dark))
                .title(TITLE).inner_size(1320.,860.).min_inner_size(940.,650.).center()
                .on_navigation(trusted).build()?;
            Ok(())
        }).on_window_event(|window,event|{
            if window.label()=="main"{if let tauri::WindowEvent::CloseRequested{api,..}=event{
                if market::busy(){api.prevent_close();std::thread::spawn(||{rfd::MessageDialog::new().set_title(TITLE).set_description("下载尚未完成，请稍后关闭启动器。").show();});}
            }}
        }).run(tauri::generate_context!())?;
    Ok(())
}
fn main(){if let Err(e)=run(){rfd::MessageDialog::new().set_title(TITLE).set_description(format!("启动失败：{e:#}")).show();}}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn isolation()->Result<()> {
        let t=tempfile::tempdir()?;let root=t.path().canonicalize()?;
        let root=PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        init(root.join("db"))?;
        let defaults=market::handle("network_get",&json!({}))?;
        assert_eq!(defaults["mode"],"auto");
        let saved=market::handle("network_set",&json!({"config":{"mode":"gh-proxy.org","limit":2,"proxy":false,"fallback":false}}))?;
        assert_eq!(saved["limit"],2);
        assert!(market::handle("network_set",&json!({"config":{"mode":"custom","custom":"http://127.0.0.1"}})).is_err());
        assert_eq!(market::handle("network_get",&json!({}))?,saved);
        market::handle("network_set",&json!({"config":defaults}))?;
        for name in ["A","游戏 B"]{let p=root.join(name);fs::create_dir(&p)?;fs::write(p.join(HTML),"StartConfig.version = '0.5.12.13'; window.modDataValueZipList=[]")?;}
        assert_eq!(scan(&root)?.as_array().unwrap().len(),2);
        let add=|name:&str|register(&root.join(name),name,"external","","");
        let a=add("A")?;let b=add("游戏 B")?;assert_ne!(a["port"],b["port"]);assert_eq!(a["game_version"],"0.5.12.13");
        db()?.execute("UPDATE games SET hidden=1 WHERE id=?1",[field(&a,"id")?])?;
        let again=add("A")?;assert_eq!(again["id"],a["id"]);assert_eq!(a["port"],again["port"]);
        assert_eq!(library(&db()?)?.len(),2);assert_eq!(scan(&root)?,json!([]));
        assert!(!trusted(&url::Url::parse("http://127.0.0.1:25000/")?));
        assert!(trusted(&url::Url::parse("http://tauri.localhost/")?));
        assert_eq!(window_size("1200,780")?,(1200.,780.));
        assert!(window_size("000,000").is_err());
        let mut z=zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("boot.json",zip::write::SimpleFileOptions::default())?;
        std::io::Write::write_all(&mut z,br#"{"name":"sample","version":"1"}"#)?;
        let path=root.join("sample.zip");fs::write(&path,z.finish()?.into_inner())?;
        let mid=game::install(&a,&path)?;
        assert_eq!(game::install(&a,&path)?,mid);
        assert_eq!(game::files(&a).len(),1);
        assert!(!game::files(&a)[0].2 && game::files(&b).is_empty());
        game::studio::smoke(&a,&b)?;
        let index=market::handle("market",&json!({"id":a["id"]}))?;
         assert_eq!(index["offline"],true);
         assert!(index["items"].as_array().unwrap().iter().all(|a|a.get("token").is_none() && a.get("url").is_none()));
        Ok(())
    }
    #[test]
    #[ignore = "explicit anonymous network probe: run alone, up to 14 MiB per route"]
    fn network_probe()->Result<()> {
        let temp=tempfile::tempdir()?;
        init(temp.path().join("isolated-probe"))?;
        let cfg=market::handle("network_set",&json!({"config":{"proxy":false}}))?;
        assert_eq!(cfg["proxy"],false);
        let results=market::handle("network_test",&json!({}))?;
        eprintln!("{results}");
        let rows=results.as_array().context("missing probe results")?;
        assert!(rows.len()>=3 && rows.iter().all(|v|v["error"].is_string() && v["ms"].is_number()));
        Ok(())
    }
}

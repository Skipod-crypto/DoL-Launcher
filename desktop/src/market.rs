//! Native release catalog, pinned Wiki attachments and isolated install jobs.
//! Only a capability from a server-side catalog can initiate an HTTP download.
use anyhow::{anyhow, bail, ensure, Context, Result};
use parking_lot::Mutex;
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{json, Value as V};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;
use zip::ZipArchive;

#[cfg(any(target_os="android",test))]
mod apk;

const CHS: &str = "Eltirosto/Degrees-of-Lewdity-Chinese-Localization";
const MOD_LIMIT: u64 = 256 << 20;
const GAME_LIMIT: u64 = 2 << 30;
const HTML: &str = "Degrees of Lewdity.html";
// key, repository, display name, release filename prefix, category, exact game version
const BASE: &[(&str, &str, &str, &str, &str, bool)] = &[
    ("ucb", "site098/mysterious", "UCB 通用战斗美化", "default.zip", "美化包", false),
    ("images", CHS, "原版图片包", "GameOriginalImagePack-", "基础图片", true),
    ("switch", "chris81605/DoL-BSA-Beauty-Switcher", "BSA 多套美化切换器", "DoL-BSA-Beauty-Switcher-", "美化工具", false),
    ("quest", "JohnLiao501/DoL-Quest-Assistant", "任务助手", "DoLQuestAssistant-", "功能模组", false),
    ("keys", "Quqooo/DoL-Hotkeys", "快捷键", "DoL-Hotkeys-", "功能模组", false),
    ("backup", "Quqooo/DoL-Advanced-Backup", "高级备份", "AdvancedBackup-", "功能模组", false),
    ("trace", "ANLINSTUDIO/Degrees-of-Lewdity-Traceability-ModSourceDisplay", "模组来源追踪", "Traceability-ModSourceDisplay-", "功能模组", false),
    ("maple", "MaplebirchLeaf/SCML-DOL-maplebirchFramework", "枫桦框架", "maplebirch-", "前置框架", true),
    ("chs", CHS, "中文汉化", "ModI18N-", "汉化", true),
];
static SNAPSHOT: LazyLock<V> = LazyLock::new(|| serde_json::from_str(include_str!("../resources/market.json")).expect("market snapshot"));
static WIKI: LazyLock<V> = LazyLock::new(|| serde_json::from_str(include_str!("../resources/wiki-index.json")).expect("wiki index"));
static PINNED: LazyLock<V> = LazyLock::new(|| serde_json::from_str(include_str!("../resources/wiki-downloads.json")).expect("wiki attachments"));
static LIVE: LazyLock<Mutex<V>> = LazyLock::new(|| Mutex::new((*SNAPSHOT).clone()));
static REFRESH: Mutex<()> = Mutex::new(());
static GAMES: LazyLock<Mutex<HashMap<String, V>>> = LazyLock::new(Default::default);
static TASKS: LazyLock<Mutex<HashMap<String, V>>> = LazyLock::new(Default::default);
static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+\b").unwrap());

fn text<'a>(obj: &'a V, key: &str) -> &'a str { obj[key].as_str().unwrap_or("") }
fn rows(v: &V) -> &[V] { v.as_array().map(Vec::as_slice).unwrap_or_default() }
fn sha(s: &str) -> String { hex::encode(Sha256::digest(s.as_bytes())) }
fn valid_hash(s: &str) -> bool { s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()) }
fn game_repo(key: &str) -> Result<&'static str> {
    match key {
        "lyra" => Ok("DoL-Lyra/Lyra"), "chs" => Ok(CHS),
        "vanilla" => Ok("Lyoko-Jeremie/DoLModLoaderBuild"), _ => bail!("未知游戏来源"),
    }
}

mod network;
mod policy;
mod upstream;
use upstream::releases;

fn file_part(part: &str) -> bool {
    if part.is_empty() || part.ends_with(['.', ' ']) || part.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)) { return false; }
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {return false;}
    !stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|s| s.chars().count()==1 && "0123456789¹²³".contains(s))
}
fn valid_asset(a: &V, repo: &str, is_mod: bool) -> bool {
    valid_for(a,repo,is_mod,cfg!(target_os="android"))
}
fn valid_for(a: &V, repo: &str, is_mod: bool, android: bool) -> bool {
    let name = text(a,"file");
    let tag = text(a,"tag");
    let hash = text(a,"sha256");
    let size = a["size"].as_u64().unwrap_or(0);
    let base = format!("https://github.com/{repo}/releases/download/");
    let Some(tail) = text(a,"url").strip_prefix(&base) else {return false};
    let max = if is_mod {MOD_LIMIT} else {GAME_LIMIT};
    let low=name.to_ascii_lowercase();
    let apk=android && !is_mod && low.ends_with(".apk") && valid_hash(hash) && matches!(repo, CHS | "DoL-Lyra/Lyra");
    size > 0 && size <= max && (valid_hash(hash) || (!is_mod && hash.is_empty()))
        && name.len() <= 180 && (low.ends_with(".zip") || apk || (is_mod && low.ends_with(".modpack"))) && file_part(name)
        && !tag.is_empty() && !tag.contains(['?', '#', '\\']) && !tag.split('/').any(|s| matches!(s,""|"."|".."))
        && !tail.contains(['?', '#', '\\']) && percent_decode_str(tail).decode_utf8().is_ok_and(|v| v.as_ref() == format!("{tag}/{name}"))
}
fn attachment(rel: &V, a: &V) -> V {
    let digest = text(a,"digest");
    json!({"file":a["name"], "url":a["browser_download_url"], "size":a["size"],
        "date":text(rel,"published_at").get(..10).unwrap_or_default(), "tag":rel["tag_name"],
        "sha256":digest.strip_prefix("sha256:").unwrap_or(digest), "game":""})
}
fn wiki_scope(i:usize)->&'static str{
    if matches!(i,66|83) || WIKI["items"][i]["visual"]==true {"beauty"}else{"mods"}
}
fn group(key:&str)->&'static str{
    if let Some(i)=key.strip_prefix("wiki-").and_then(|x|x.parse::<usize>().ok()){return wiki_scope(i)}
    match key{"images"|"switch"|"ucb"=>"beauty",_=>"mods"}}
fn refresh() -> Result<Vec<String>> {
    let _guard = REFRESH.try_lock().context("目录正在刷新")?;
    let mut updated = LIVE.lock().clone();
    let mut warnings = Vec::new();
    let mut repos: Vec<_> = BASE.iter().filter(|s|policy::enabled(group(s.0))).map(|s|s.1).collect();
    repos.sort_unstable(); repos.dedup();
    let mut fetched = HashMap::new();
    for chunk in repos.chunks(4) {
        let jobs: Vec<_> = chunk.iter().map(|&r|(r,thread::spawn(move || releases(r,"market",true)))).collect();
        for (repo, job) in jobs { fetched.insert(repo,job.join().unwrap_or_else(|_|Err(anyhow!("获取发行目录失败")))); }
    }
    for &(key,repo,label,prefix,_,exact) in BASE {
        let Some(answer)=fetched.get(repo)else{continue};
        let data = match answer {
            Ok(v) => v, Err(e) => {warnings.push(format!("{label}：{e}")); continue;}
        };
        let source=text(&data[0],"catalog_source");
        if source!="实时发行源" {warnings.push(format!("{label}：{source}"));}
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        for rel in rows(data) {
            if rel["draft"] == true || (rel["prerelease"] == true && key != "ucb") { continue; }
            for raw in rows(&rel["assets"]) {
                let name = text(raw,"name");
                if key == "ucb" { if name != prefix { continue; } }
                else if !name.starts_with(prefix) || !name.ends_with(".mod.zip") {continue;}
                let mut a = attachment(rel,raw);
                if key == "ucb" && text(&a,"sha256").is_empty() && SNAPSHOT[key][0]["url"]==a["url"] && SNAPSHOT[key][0]["size"]==a["size"] { a["sha256"] = SNAPSHOT[key][0]["sha256"].clone(); }
                if !valid_asset(&a,repo,true) || !policy::permits(group(key), &a) {continue;}
                let game = if exact { let Some(v)=VERSION.find(name) else {continue}; v.as_str() } else {""};
                if seen.insert(game.to_owned()) {a["game"] = json!(game); found.push(a);}
            }
        }
        if found.is_empty() { warnings.push(format!("{label}：无符合要求的附件")); continue; }
        found.extend(rows(&updated[key]).iter().filter(|a|!seen.contains(text(a,"game"))).cloned());
        updated[key] = V::Array(found);
    }
    *LIVE.lock() = updated;
    Ok(warnings)
}

fn lyra(name: &str) -> (String,String) {
    static PAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"lyra-[0-9.]+a-(.+?)-[0-9]{3,4}(?:\.[0-9]+)?\.zip$").unwrap());
    let variant = PAT.captures(name).and_then(|c|c.get(1)).map(|v|v.as_str()).unwrap_or("base");
    let label = match variant {
        "base"=>"基础版（仅本体+汉化+作弊+CSD）", "besc-hikari-ucb"=>"BESC 身体 + Hikari 特写 + 战斗美化",
        "besc-hikari"=>"BESC 身体 + Hikari 特写", "besc-ucb"=>"BESC 身体 + 战斗美化", "besc"=>"BESC 身体美化",
        "goose-ucb"=>"Goose 特写 + 通用战斗美化", "goose"=>"Goose 特写", "hikari"=>"Hikari 特写",
        "au-a-ucb"=>"AU 中性特写 + 战斗美化", "au-f-ucb"=>"AU 女性特写 + 战斗美化", "au-m-ucb"=>"AU 男性特写 + 战斗美化",
        "au-a"=>"AU 中性特写", "au-f"=>"AU 女性特写", "au-m"=>"AU 男性特写", "ucb"=>"通用战斗美化",
        v if v.contains("polyfill") => return (variant.into(),format!("兼容版 · {variant}")), v=>v,
    };
    (variant.into(),label.into())
}
const CHS_PARTS:[(&str,&str);2]=[("chs","ModI18N"),("images","GameOriginalImagePack")];

fn companions(tag:&str,game:&str,rel:Option<&V>)->Result<Vec<V>> {
    ensure!(!game.is_empty() && tag.starts_with(&format!("v{game}-chs-")),"无法确认汉化发行版本，请在模组市场手动选择");
    CHS_PARTS.iter().map(|&(key,name)|{
        let filename=if key=="chs" {format!("ModI18N-{}.mod.zip",&tag[1..])} else {format!("GameOriginalImagePack-{game}.mod.zip")};
        let pinned=rows(&SNAPSHOT[key]).iter().find(|a|a["tag"]==tag && a["game"]==game && a["file"]==filename);
        let live=rel.filter(|r|r["tag_name"]==tag).and_then(|r|rows(&r["assets"]).iter().find(|a|a["name"]==filename).map(|a|attachment(r,a)));
        let mut a=live.filter(|x|valid_asset(x,CHS,true)).or_else(||pinned.cloned()).with_context(||format!("发行版缺少 {filename}"))?;
        ensure!(valid_asset(&a,CHS,true),"{name} 未提供有效的同版 SHA-256，不能自动启用");
        a["boot"]=json!(name);a["game"]=json!(game);Ok(a)
    }).collect()
}

fn catalog(source: &str) -> Result<V> {
    release_catalog(source,&releases(game_repo(source)?,"catalog",false)?,cfg!(target_os="android"))
}
fn release_catalog(source:&str, releases:&V, android:bool)->Result<V> {
    let repo = game_repo(source)?;
    let mut out = Vec::new();
    let mut cache = HashMap::new();
    for rel in rows(releases) {
        if rel["draft"] == true { continue; }
        let mut assets=Vec::new();
        for raw in rows(&rel["assets"]) {
            let mut a = attachment(rel,raw);
            let low = text(raw,"name").to_ascii_lowercase();
            if !valid_for(&a,repo,false,android) || !valid_hash(text(&a,"sha256")) || low.ends_with(".mod.zip") || low.contains("imagepack") {continue;}
            let is_apk=low.ends_with(".apk");
            if source == "lyra" {
                if !low.starts_with("dol-") || !low.contains("-lyra-") {continue;}
                let (variant,label)=lyra(&low.replace(".apk",".zip"));
                a["variant"]=json!(variant); a["label"]=json!(label); a["kind"]=json!("整合包");
            } else {
                if !low.contains("modloader") {continue;}
                let legacy = low.contains("polyfill");
                a["variant"] = json!(if legacy {"polyfill"} else {"std"});
                a["label"] = json!(if legacy {"兼容版"} else {"标准版"});
                a["kind"] = json!(if source=="chs" {"中文套装"} else {"原版"});
                if source=="chs" {
                    let Some(game)=VERSION.find(&low) else {continue};
                    let Ok(parts)=companions(text(rel,"tag_name"),game.as_str(),Some(rel)) else {continue};
                    if !is_apk {a["label"]=json!(format!("{} · 含汉化和原图",text(&a,"label")));}
                    a["parts"]=json!(parts);
                }
            }
            a["is_apk"]=json!(is_apk);
            if is_apk {a["apk_size"]=a["size"].clone();}
            let token=sha(&format!("game:{source}:{}:{}",text(&a,"url"),text(&a,"sha256")));
            a["token"]=json!(token); a["source"]=json!(source); a["name"]=raw["name"].clone();
            a["digest"]=json!(text(raw,"digest")); a["installable"]=json!(true);
            cache.insert(token,a.clone());
            if source=="chs" {
                let total=a["size"].as_u64().unwrap_or(0)+rows(&a["parts"]).iter().filter_map(|p|p["size"].as_u64()).sum::<u64>();
                a["size"]=json!(total);a.as_object_mut().unwrap().remove("parts");
            }
            assets.push(a);
        }
        if android {assets.sort_by_key(|a|a["is_apk"]!=true);}
        if !assets.is_empty() {out.push(json!({"tag":rel["tag_name"],"published":rel["published_at"],"catalog_source":rel["catalog_source"],"assets":assets}));}
    }
    let mut games=GAMES.lock();
    games.retain(|_,x|text(x,"source")!=source); games.extend(cache);
    Ok(V::Array(out))
}

fn wiki_match(i: usize, game: &str) -> Option<String> {
    match i {
        0 | 86 => {
            let min=if i==0 {"0.5.11.9"} else {"0.5.10.12"};
            let parse=|v:&str| v.split('.').map(|s|s.parse::<u32>()).collect::<std::result::Result<Vec<_>,_>>().ok();
            let current=parse(game)?;
            (current.len()==4 && current>=parse(min)?).then(||format!("≥ {min}"))
        }
        7 => (game=="0.5.11.9").then(||game.into()), 8 => (game=="0.5.12.13").then(||game.into()),
        74 => matches!(game,"0.5.12.13"|"0.5.13.8").then(||game.into()),
        101 => matches!(game,"0.5.8.10"|"0.5.11.9"|"0.5.12.13").then(||game.into()),
        _ => Some(String::new()),
    }
}
fn annotate(a: &mut V, row: &V, i: usize) {
    a["index"]=json!(i); a["author"]=row["author"].clone(); a["alias"]=row["name"].clone(); a["link"]=row["link"].clone();
}
fn market(game: &str, files: Vec<(String,PathBuf,bool)>) -> V {
    let wiki=rows(&WIKI["items"]);
    let mut items=Vec::new();
    let mut missing=Vec::new();
    let mut pinned=HashSet::new();
    let mut covered=HashSet::new();
    let data=LIVE.lock().clone();
    for &(key,repo,label,_,kind,exact) in BASE {
        let idx=wiki.iter().position(|w|text(w,"repo").eq_ignore_ascii_case(repo));
        if let Some(i)=idx {pinned.insert(i);}
        let before=items.len();
        for raw in rows(&data[key]) {
            if (exact && game!=text(raw,"game")) || !valid_asset(raw,repo,true) {continue;}
            let mut a=raw.clone();
            a["key"]=json!(key); a["repo"]=json!(repo); a["label"]=json!(label); a["kind"]=json!(kind);
            if key=="switch" {
                a["hint"]=json!("需启用枫桦框架（maplebirch，推荐 5.x）和 BeautySelectorAddon ≥ 2.9.0。进入游戏后在侧栏找「美化切換」；切换器本身不含美化素材。");
            }
            if let Some(i)=idx {annotate(&mut a,&wiki[i],i); covered.insert(i);}
            items.push(a);
        }
        if exact && before==items.len() {missing.push(label);}
    }
    for raw in rows(&PINNED) {
        let Some(i)=raw["index"].as_u64().map(|x|x as usize) else {continue};
        let Some(row)=wiki.get(i) else {continue};
        pinned.insert(i);
        if i==74 && text(raw,"game")!=game {continue;}
        let Some(target)=wiki_match(i,game) else {continue};
        let repo=text(row,"repo");
        if text(raw,"repo")!=repo || !valid_asset(raw,repo,true) {continue;}
        let kind=if matches!(i,66|83) {"美化包"} else if row["visual"]==true {"外观与界面"} else {"功能模组"};
        let hint=match i {
             74 if game=="0.5.12.13"=>"主包 v2.5.8。请先启用枫桦框架 ≥ 5.6.1，再启用本包。按作者要求在游戏中完成验证。",
             74=>"主包 v3.1.7。请先启用枫桦框架 ≥ 5.6.5，再启用本包。按作者要求在游戏中完成验证。",
            66=>"三个模型选其一，需要 BeautySelectorAddon 2.x。", 83=>"需要 BeautySelectorAddon 2.x；Art+ 是扩展，不是主包。",
            8=>"另需同一发行页的 StoneFreeHost 1.0.0，请先导入前置。", 3=>"需要 maplebirch ≥ 5.0.0。",
            81=>"需要 maplebirch ≥ 5.5.6。",87=>"请核对 BeautySelectorAddon 和 maplebirch 前置。", _=>"",
        };
        let suffix=match text(raw,"boot") {
            "【AUandrogynous】model"=>" · 中性模型", "【AUfemale】model"=>" · 女性模型", "【AUmale】model"=>" · 男性模型",
            "inuno art+"=>" · Art+ 扩展", "Inuno"=>" · 主包", _=>"",
        };
        let mut a=raw.clone();
        a["key"]=json!(format!("wiki-{i}")); a["label"]=json!(format!("{}{suffix}",text(row,"name")));
        a["game"]=json!(target); a["kind"]=json!(kind); a["hint"]=json!(hint);
        annotate(&mut a,row,i); covered.insert(i); items.push(a);
    }
    for a in &mut items {
        let hash=text(a,"sha256");
        let token=sha(&format!("{}:{hash}",text(a,"key")));
        let known=files.iter().find(|(_,path,_)| path.parent().and_then(Path::file_name).is_some_and(|s|s=="packages") && path.file_name().and_then(|s|s.to_str()).is_some_and(|name|name.starts_with(&hash[..16])));
        a["token"]=json!(token); a["mid"]=json!(known.map(|x|x.0.as_str()).unwrap_or("")); a["enabled"]=json!(known.is_some_and(|x|x.2));
    }
    for (i,w) in wiki.iter().enumerate() {
        if covered.contains(&i) {continue;}
        items.push(json!({"index":i,"label":w["name"],"repo":w["repo"],"link":w["link"],"author":w["author"],
            "kind":if w["visual"]==true {"外观与界面"} else {"模组"},
            "reason":if i==74 {"仅提供 0.5.12.13 和 0.5.13.8 对应的主包"} else if pinned.contains(&i) {"没有匹配当前游戏版本的附件"} else {"未核验可直装附件"}}));
    }
    json!({"items":items,"missing":missing,"wikiCount":wiki.len(),"revision":WIKI["revision"],"warnings":[]})
}

// Tasks are process-local. Never hold the task lock while doing I/O or calling
// the version/config layer. A second click cannot start the same job twice.
fn running(v: &V) -> bool { !matches!(text(v,"status"),"complete" | "failed") }
pub fn busy() -> bool { TASKS.lock().values().any(running) }
fn progress(id: &str, patch: V) {
    if let Some(dst)=TASKS.lock().get_mut(id).and_then(V::as_object_mut) {
        if let V::Object(fields)=patch {dst.extend(fields);}
    }
}
fn spawn(key: String, work: impl FnOnce(&str)->Result<V> + Send + 'static) -> Result<V> {
    let task=Uuid::new_v4().simple().to_string();
    let limit=network::config()?["limit"].as_u64().unwrap_or(4) as usize;
    {
        let mut tasks=TASKS.lock();
        ensure!(!tasks.values().any(|t| running(t) && text(t,"job")==key),"该任务已经在进行中");
        ensure!(tasks.values().filter(|t| running(t)).count()<limit,"已达到并发上限（{limit}），请稍后重试");
        if tasks.len()>=256 {
            if let Some(old)=tasks.iter().filter(|(_,v)|!running(v)).min_by_key(|(_,v)|v["created"].as_i64().unwrap_or_default()).map(|(id,_)|id.clone()) {tasks.remove(&old);}
        }
        tasks.insert(task.clone(),json!({"job":key,"status":"starting","created":chrono::Utc::now().timestamp_millis(),"percent":0,"total":0,"done":0}));
    }
    let id=task.clone();
    let result=thread::Builder::new().name("dol-install".into()).spawn(move || {
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||work(&id)));
        let patch=match result {
            Ok(Ok(mut value))=>{value["status"]=json!("complete"); value["percent"]=json!(100); value},
            Ok(Err(err))=>json!({"status":"failed","error":format!("{err:#}")}),
            Err(_)=>json!({"status":"failed","error":"后台任务异常退出，请核对目标版本"}),
        };
        progress(&id,patch);
    });
    if let Err(e)=result {TASKS.lock().remove(&task); return Err(e.into());}
    Ok(json!({"task":task}))
}

fn scoped_download(scope:&str,id: &str, a: &V, repo: &str, is_mod: bool, dst: &Path) -> Result<()> {
    policy::authorize(scope,a)?;
    ensure!(valid_asset(a,repo,is_mod),"未核准的下载附件");
    network::transfer(id,a,dst)?;
    policy::authorize(scope,a)
}

// zip 2.x may collapse duplicate central-directory names. Check the original
// entry count before parsing or writing; support single-disk ZIP and ZIP64.
pub(crate) fn entry_count(src: &mut File, bytes: u64) -> Result<u64> {
    let mut tail=vec![0u8;bytes.min(65535+22) as usize];
    src.seek(SeekFrom::End(-(tail.len() as i64)))?;
    src.read_exact(&mut tail)?;
    let u16le=|b:&[u8]| u16::from_le_bytes([b[0],b[1]]);
    let u64le=|b:&[u8]| u64::from_le_bytes(b[..8].try_into().unwrap());
    let p=tail.windows(22).rposition(|w| w.starts_with(b"PK\x05\x06")).context("找不到 ZIP 目录")?;
    let end=&tail[p..];
    ensure!(end.len()==22+u16le(&end[20..]) as usize && end[4..8]==[0;4] && end[8..10]==end[10..12],"不支持分卷或异常 ZIP 目录");
    let count=u16le(&end[10..]);
    if count!=u16::MAX {return Ok(count as u64);}
    ensure!(p>=20 && &tail[p-20..p-16]==b"PK\x06\x07","ZIP64 索引缺失");
    let mut hdr=[0u8;56];
    src.seek(SeekFrom::Start(u64le(&tail[p-12..])))?;
    src.read_exact(&mut hdr)?;
    ensure!(&hdr[..4]==b"PK\x06\x06" && hdr[16..24]==[0;8] && hdr[24..32]==hdr[32..40],"ZIP64 目录异常");
    Ok(u64le(&hdr[32..]))
}
pub(crate) fn checked_path(name: &str) -> Result<PathBuf> {
    let n=name.strip_suffix('/').unwrap_or(name);
    ensure!(n.len()<=2048 && n.split('/').all(file_part) && n.split('/').count()<=64,"压缩包包含不安全路径：{name}");
    Ok(PathBuf::from(n))
}

// A None destination verifies the mod archive in place; it is never unpacked
// over a game. A Some destination is always a fresh, private staging directory.
fn inspect_zip(id: &str, path: &Path, dest: Option<&Path>) -> Result<Option<PathBuf>> {
    let mut file=File::open(path)?;
    let size=file.metadata()?.len();
    let game=dest.is_some();
    let (max_bytes,max_count,max_expanded) = if game {(GAME_LIMIT,150000u64,6u64<<30)} else {(MOD_LIMIT,100000u64,1u64<<30)};
    ensure!(size>0 && size<=max_bytes,"ZIP 文件大小超出限制");
    let count=entry_count(&mut file,size)?;
    ensure!(count>0 && count<=max_count,"ZIP 文件数量不合法");
    file.rewind()?;
    let mut zip=ZipArchive::new(file)?;
    ensure!(zip.len() as u64==count,"ZIP 存在重名条目或目录不一致");
    let mut seen=HashSet::new();
    let mut expanded=0u64;
    let mut boot=false;
    let mut roots=Vec::new();
    for i in 0..zip.len() {
        let m=zip.by_index(i)?;
        let rel=checked_path(m.name())?;
        ensure!(seen.insert(rel.to_string_lossy().to_lowercase()),"ZIP 包含重复文件路径");
        ensure!(matches!(m.unix_mode().unwrap_or(0)&0o170000,0|0o100000|0o040000),"不允许链接或特殊文件");
        ensure!(m.size()<=max_expanded-expanded,"ZIP 展开总大小超出限制");
        expanded+=m.size();
        if m.is_dir() {ensure!(m.size()==0,"ZIP 目录条目含有文件数据"); continue;}
        if !game && m.name()=="boot.json" {ensure!(m.size()<=4<<20,"boot.json 过大"); boot=true;}
        if game && rel.file_name().is_some_and(|s|s==HTML) && m.size()>0 && rel.components().count()<=2 {
            roots.push(rel.parent().unwrap_or(Path::new("")).to_owned());
        }
    }
    if game {ensure!(roots.len()==1,"需要唯一的 {HTML}（位于根目录或一层子目录）");}
    else {ensure!(boot,"模组 ZIP 根目录缺少 boot.json");}
    if game {progress(id,json!({"status":"extracting","message":"解压游戏","done":0,"total":expanded,"percent":0}));}
    let mut done=0u64;
    for i in 0..zip.len() {
        let mut m=zip.by_index(i)?;
        if m.is_dir() {continue;}
        let expected=m.size();
        let mut output=if let Some(root)=dest {
            let target=root.join(checked_path(m.name())?);
            let parent=target.parent().context("无效解压路径")?;
            fs::create_dir_all(parent)?;
            ensure!(parent.canonicalize()?.starts_with(root),"解压路径越界");
            Some(File::create_new(target)?)
        } else {None};
        let mut bounded=(&mut m).take(expected+1);
        let written=match &mut output {Some(f)=>io::copy(&mut bounded,f)?,None=>io::copy(&mut bounded,&mut io::sink())?};
        ensure!(written==expected,"解压内容长度异常");
        done+=written;
        if game && (i%64==0 || done==expanded) {progress(id,json!({"done":done,"percent":100*done/expanded.max(1)}));}
    }
    Ok(roots.pop())
}
fn prepare_chs(scope:&str,id:&str,parts:&[V],tmp:&Path,existing:Option<&V>)->Result<Vec<PathBuf>> {
    ensure!(parts.len()==2,"缺少汉化或图片组件");
    let installed=existing.map(crate::game::files).unwrap_or_default();
    let mut paths=Vec::new();
    for (a,(_,name)) in parts.iter().zip(CHS_PARTS) {
        policy::authorize(scope,a)?;
        ensure!(valid_asset(a,CHS,true) && a["boot"]==name,"非法汉化组件");
        let hash=text(a,"sha256");
        let mut path=tmp.join(text(a,"file"));
        let cached=installed.iter().find(|(_,p,_)|p.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.starts_with(&hash[..16])) && fs::metadata(p).is_ok_and(|m|Some(m.len())==a["size"].as_u64()) && fs::read(p).is_ok_and(|bytes|hex::encode(Sha256::digest(bytes))==hash));
        if let Some((_,p,_))=cached {path=p.clone();} else {
            progress(id,json!({"done":0,"percent":0,"message":format!("下载 {name}")}));
            scoped_download(scope,id,a,CHS,true,&path).with_context(||format!("下载 {name} 失败"))?;
        }
        inspect_zip(id,&path,None)?;
        ensure!(crate::game::boot(File::open(&path)?)?["name"]==name,"{name} 元数据不符");
        paths.push(path);
    }
    Ok(paths)
}

fn apply_chs(v:&V,parts:&[V],paths:&[PathBuf])->Result<()> {
    ensure!(v["source"]=="chs" && paths.len()==2 && parts.len()==2 && parts.iter().all(|a|a["game"]==v["game_version"] && a["tag"]==v["tag"]),"汉化组件与游戏版本不一致");
    let existing=crate::game::files(v);
    let mut ids=vec![];
    for (a,path) in parts.iter().zip(paths) {
        let mid=match existing.iter().find(|(_,p,_)|p==path) {
            Some((mid,_,_))=>mid.clone(),None=>crate::game::install(v,path)?,
        };
        ids.push((mid,text(a,"sha256").to_owned(),text(a,"boot").to_owned()));
    }
    crate::game::activate_chs(v,&ids)
}

fn repair_chs(b:&V)->Result<V> {
    let vid=text(b,"id").to_owned();let v=crate::version(&vid)?;
    ensure!(v["source"]=="chs" && Path::new(text(&v,"path")).join(HTML).is_file(),"仅支持已安装的汉化组版本");
    spawn(format!("repair:{vid}"),move |id| {
        let tag=text(&v,"tag");let game=text(&v,"game_version");
        let parts=match companions(tag,game,None) {
            Ok(p)=>p, Err(_)=>{let rels=releases(CHS,"repair",false)?;companions(tag,game,rows(&rels).iter().find(|r|r["tag_name"]==tag))?}
        };
        let tmp=tempfile::tempdir_in(crate::data())?;
        let paths=prepare_chs("repair",id,&parts,tmp.path(),Some(&v))?;
        let current=crate::version(&vid)?;
        ensure!(current["path"]==v["path"],"游戏路径已变化");
        for part in &parts {policy::authorize("repair",part)?;}
        apply_chs(&current,&parts,&paths)?;
        Ok(json!({"id":vid}))
    })
}

fn install_game(id: &str, zip: &Path, name: &str, source: &str, tag: &str, variant: &str,parts:&[V]) -> Result<V> {
    let versions=crate::data().join("versions");
    fs::create_dir_all(&versions)?;
    ensure!(versions.canonicalize()?.parent()==Some(crate::data().canonicalize()?.as_path()),"版本目录不可指向其他目录");
    let staging=tempfile::Builder::new().prefix("game-").rand_bytes(16).tempdir_in(&versions)?;
    let root=staging.path().canonicalize()?;
    let wrapper=match zip.extension().is_some_and(|e|e.eq_ignore_ascii_case("apk")) {
        #[cfg(any(target_os="android",test))]
        true=>{apk::extract(id,zip,&root)?; PathBuf::new()},
        _=>inspect_zip(id,zip,Some(&root))?.context("未找到游戏根目录")?,
    };
    let tmp=tempfile::tempdir_in(crate::data())?;
    let paths=if source=="chs" {prepare_chs("games",id,parts,tmp.path(),None)?} else {vec![]};
    progress(id,json!({"status":"registering","message":"登记版本"}));
    let entry=crate::register_prepared(&staging.path().join(wrapper),name,source,tag,variant,|v|{
        if source=="chs" {apply_chs(v,parts,&paths)?;} Ok(())
    })?;
    // Only successful registration promotes this directory to a permanent install.
    let _installed=staging.keep();
    Ok(json!({"id":entry["id"]}))
}
fn start_game(b: &V) -> Result<V> {
    let token=text(b,"token");
    if !token.is_empty() {
        let asset=GAMES.lock().get(token).cloned().context("无效的游戏发行令牌，请刷新目录")?;
        policy::authorize("games",&asset)?;
        for part in rows(&asset["parts"]) {policy::authorize("games",part)?;}
        return spawn(format!("game:{token}"),move |id| {
            let tmp=tempfile::tempdir_in(crate::data())?;
            let path=tmp.path().join(if asset["is_apk"]==true {"game.apk"} else {"game.zip"});
            let source=text(&asset,"source");
            scoped_download("games",id,&asset,game_repo(source)?,false,&path)?;
            let name=Path::new(text(&asset,"file")).file_stem().and_then(|s|s.to_str()).context("无效的发行文件名")?;
            install_game(id,&path,name,source,text(&asset,"tag"),text(&asset,"variant"),rows(&asset["parts"]))
        });
    }
    let raw=text(b,"path").trim().trim_matches('"');
    let path=Path::new(raw);
    #[cfg(target_os="android")]
    let path=crate::android::import_path(path,if path.extension().is_some_and(|e|e.eq_ignore_ascii_case("apk")){"apk"}else{"zip"})?;
    #[cfg(target_os="android")]
    let path=path.as_path();
    #[cfg(not(target_os="android"))]
    ensure!(path.is_absolute() && !raw.starts_with([ '/', '\\' ]) && path.extension().is_some_and(|s|s.eq_ignore_ascii_case("zip")),"请指定本机 ZIP 文件的绝对路径");
    let meta=fs::symlink_metadata(path)?;
    ensure!(meta.is_file() && meta.len()<=GAME_LIMIT,"请选择有效的本机游戏包");
    let path=path.canonicalize()?;
    #[cfg(windows)]
    ensure!(!path.to_string_lossy().to_ascii_lowercase().starts_with(r"\\?\unc\"),"禁止网络路径");
    spawn(sha(&path.to_string_lossy()),move |id|{
        let name=path.file_stem().and_then(|s|s.to_str()).unwrap_or("本地版本");
        install_game(id,&path,name,"local","", "",&[])
    })
}
fn start_mod(b: &V) -> Result<V> {
    let vid=text(b,"id").to_owned();
    let v=crate::version(&vid)?;
    let token=text(b,"token");
    ensure!(valid_hash(token),"无效的模组令牌");
    let list=market(text(&v,"game_version"),Vec::new());
    let asset=rows(&list["items"]).iter().find(|a|text(a,"token")==token).cloned().context("模组与目标游戏版本不符或目录已更新")?;
    let scope=group(text(&asset,"key"));policy::authorize(scope,&asset)?;
    spawn(format!("mod:{vid}:{token}"),move |id| {
        let tmp=tempfile::tempdir_in(crate::data())?;
        let path=tmp.path().join(text(&asset,"file"));
        scoped_download(scope,id,&asset,text(&asset,"repo"),true,&path)?;
        if asset["index"]!=74 {inspect_zip(id,&path,None)?;}
        let boot=crate::game::boot(File::open(&path)?)?;
        let label=text(&boot,"name");
        ensure!(!label.trim().is_empty() && (asset["boot"].is_null() || text(&asset,"boot")==label),"模组名称与发行记录不符");
        let current=crate::version(&vid)?;
        ensure!(current["path"]==v["path"] && current["game_version"]==v["game_version"],"下载期间目标游戏已变更");
        policy::authorize(scope,&asset)?;
        let mid=crate::game::install(&current,&path)?;
        Ok(json!({"id":vid,"mid":mid,"label":label}))
    })
}

fn local_index() -> V {
     let items: Vec<_> = rows(&WIKI["items"]).iter().enumerate().map(|(i,w)| json!({
         "index":i, "label":w["name"], "author":w["author"], "repo":w["repo"],
         "kind":if wiki_scope(i)=="beauty" {"外观与界面"} else {"模组"},
         "reason":"本地索引"
     })).collect();
     json!({"wikiCount":items.len(),"revision":WIKI["revision"],"items":items,"warnings":[],"offline":true})
 }

 pub fn handle(op: &str,b: &V) -> Result<V> {
    ensure!(b.get("url").is_none(),"只接受已登记的发行令牌");
    match op {
        "policyCheck"=>policy::check(),
        "network_test"=>bail!("此版本暂停外部测速"),
        "network_get"|"network_set"=>network::handle(op,b),
        "market"=>{
            let vid=text(b,"id");
            let (v,files)=if vid.is_empty() {(V::Null,Vec::new())} else {
                let v=crate::version(vid)?;
                let files=crate::game::files(&v);
                (v,files)
            };
            // Public, bundled metadata remains browsable with no game or no signed download access.
             // Do not expose attachment capabilities, links or package status in this mode.
             if vid.is_empty() || (!policy::enabled("mods") && !policy::enabled("beauty")) {
                 return Ok(local_index());
             }
            let warnings=if b["refresh"]==true {refresh()?}else{Vec::new()};
            let mut result=market(text(&v,"game_version"),files);
            result["warnings"]=json!(warnings);
            if let Some(items)=result["items"].as_array_mut() {
                items.retain(|a|if a["token"].is_string(){policy::permits(group(text(a,"key")),a)}else{
                    a["index"].as_u64().is_some_and(|i|policy::enabled(wiki_scope(i as usize)))
                });
                for a in items {if let Some(fields)=a.as_object_mut(){fields.remove("url");fields.remove("link");}}
            }
            Ok(result)
        }
        "catalog"=>{
            ensure!(policy::enabled("games") || policy::enabled("apk"),"在线发行目录暂停");
            let mut listing=catalog(text(b,"source"))?;
            if let Some(groups)=listing.as_array_mut(){
                let cache=GAMES.lock();
                for group in groups.iter_mut(){if let Some(assets)=group["assets"].as_array_mut(){
                    assets.retain(|a|cache.get(text(a,"token")).is_some_and(|item|{
                        (policy::permits("games",item) && rows(&item["parts"]).iter().all(|part|policy::permits("games",part))) || (item["is_apk"]==true && policy::permits("apk",item))
                    }));
                    for a in assets{if let Some(m)=a.as_object_mut(){m.remove("url");}}
                }}
                groups.retain(|g|!rows(&g["assets"]).is_empty());
            }
            Ok(listing)
        },
        "repairChs"=>{policy::require("repair")?;repair_chs(b)},
        "install"=>{if !text(b,"token").is_empty(){policy::require("games")?;}start_game(b)},
        #[cfg(target_os="android")]
        "downloadApk"=>{policy::require("apk")?;apk::start_download(b)},
        #[cfg(target_os="android")]
        "openInstaller"=>{policy::require("apk")?;apk::installer(b)},
        "downloadMod"=>{ensure!(policy::enabled("mods")||policy::enabled("beauty"),"资源下载暂停");start_mod(b)},
        "task"=>TASKS.lock().get(text(b,"task")).cloned().context("任务不存在或已过期"),
        _=>bail!("不支持的市场操作"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feature_groups(){assert_eq!(group("images"),"beauty");assert_eq!(group("quest"),"mods");}
    #[test]
    fn chs_matches_release_not_just_game() {
        let parts=companions("v0.5.12.13-chs-1.0.1a","0.5.12.13",None).unwrap();
        assert_eq!(parts[0]["boot"],"ModI18N");
        assert_eq!(parts[1]["boot"],"GameOriginalImagePack");
        assert!(companions("v0.5.12.13-chs-1.0.1a","0.5.8.10",None).is_err());
        assert!(companions("v0.5.12.13-chs-missing","0.5.12.13",None).is_err());
        assert!(companions("v0.5.11.9-chs-1.0.0a","0.5.11.9",None).is_ok());
    }

    #[test]
    #[ignore = "real CHS release and headless integration; run alone in an isolated profile"]
    fn chs_bundle_and_repair() -> Result<()> {
        let temp=tempfile::tempdir()?;
        crate::init(temp.path().join("sandbox"))?;
        let tag="v0.5.12.13-chs-1.0.1a";
        let game="0.5.12.13";
        let parts=companions(tag,game,None)?;
        let src=PathBuf::from(std::env::var("DOL_TEST_HTML")?);
        ensure!(hex::encode(Sha256::digest(fs::read(&src)?))=="9ecc02d91e481054bed564a4fe1975dd5c2e38edc051e9fac350ae5bebe282a5","unexpected game fixture");
        let root=temp.path().join("game");fs::create_dir(&root)?;fs::copy(src,root.join(HTML))?;
        let v=crate::register(&root,"isolated","chs",tag,"std")?;
        ensure!(v["game_version"]==game,"detected {}",v["game_version"]);
        let file=PathBuf::from(std::env::var("DOL_TEST_PACK")?);
        let img=temp.path().join(text(&parts[1],"file"));fs::copy(file,&img)?;
        let mid=crate::game::install(&v,&img)?;
        let mut state=crate::data().join("mod-library");state.push(text(&v,"id"));state.push("order.json");
        fs::write(state,serde_json::to_vec(&json!({"order":[mid],"enabled":[mid],"hidden":[]}))?)?;
        let port=std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let mut server=v.clone();server["port"]=json!(port);
        let url=crate::game::origin(&server)?;
        let http=Client::builder().no_proxy().build()?;
        let manifest=||->Result<Vec<String>>{Ok(http.get(format!("{url}modList.json")).send()?.error_for_status()?.json()?)};
        assert_eq!(manifest()?,vec![format!("mods/{mid}.zip")]);
        let task=repair_chs(&v)?;
        let started=Instant::now();
        loop {
            let result=handle("task",&task)?;
            if result["status"]=="complete" {break;}
            ensure!(result["status"]!="failed" && started.elapsed().as_secs()<120,"{result}");
            thread::sleep(Duration::from_millis(150));
        }
        let list=manifest()?;assert_eq!(list.len(),2);assert_eq!(list[1],format!("mods/{mid}.zip"));
        for (rel,asset) in list.iter().zip(&parts) {
            let bytes=http.get(format!("{url}{rel}")).send()?.error_for_status()?.bytes()?;
            assert_eq!(hex::encode(Sha256::digest(&bytes)),text(asset,"sha256"));
            eprintln!("served {}: {} bytes",asset["boot"],bytes.len());
        }
        let cache=prepare_chs("repair","reuse",&parts,temp.path(),Some(&v))?;
        apply_chs(&v,&parts,&cache)?;
        assert_eq!(manifest()?,list);assert_eq!(crate::game::files(&v).len(),2);
        let fresh=temp.path().join("fresh");fs::create_dir(&fresh)?;fs::copy(root.join(HTML),fresh.join(HTML))?;
        let second=crate::register_prepared(&fresh,"new","chs",tag,"std",|entry|apply_chs(entry,&parts,&cache))?;
        assert_ne!(v["id"],second["id"]);
        assert_eq!(crate::game::files(&second).iter().filter(|x|x.2).count(),2);
        if std::env::var_os("DOL_TEST_EDGE_EXE").is_some() {
            let status=std::process::Command::new("node").arg("tests/chs-runtime.mjs")
                .arg(&url).arg(temp.path().join("edge")).status()?;
            ensure!(status.success(),"未检测到中文开局文本");
        }
        Ok(())
    }
    // Explicit live probe: uses the release downloader, never registers or starts a game.
    #[test]
    #[ignore = "downloads the 16.4 MiB public CHS release to a temporary directory"]
    fn chs_transport() -> Result<()> {
        let name="DoL-ModLoader-0.5.12.13-v2.101.1.zip";
        let tag="v0.5.12.13-chs-1.0.1a";
        let a=json!({"file":name,"tag":tag,"size":17224792,
            "url":format!("https://github.com/{CHS}/releases/download/{tag}/{name}"),
            "sha256":"2d4636840220cd4ca8cd4c7a1104fb5483f207a44383b9d56cc77a6d2b033917"});
        let temp=tempfile::tempdir()?;
        let dst=temp.path().join(name);
        scoped_download("games","transport-test",&a,CHS,false,&dst)?;
        let bytes=fs::read(dst)?;
        assert_eq!(hex::encode(Sha256::digest(&bytes)),text(&a,"sha256"));
        eprintln!("verified {} bytes, SHA-256 {}",bytes.len(),text(&a,"sha256"));
        Ok(())
    }
    #[test]
    fn wiki_snapshot_parity() {
        for (game,direct) in [("0.5.12.13",39),("0.5.11.9",37),("0.5.8.10",34)] {
            let result=market(game,Vec::new());
            let cards=rows(&result["items"]);
            assert_eq!(cards.len(),112);
            assert_eq!(cards.iter().filter_map(|x|x["index"].as_u64()).collect::<HashSet<_>>().len(),107);
            assert_eq!(cards.iter().filter_map(|x|x["token"].as_str()).collect::<HashSet<_>>().len(),direct);
            assert_eq!(cards.iter().filter(|x|x["index"]==66 && !x["token"].is_null()).count(),3);
        }
    }
    #[test]
    fn deadwood_versions() {
         for (game,tag) in [("0.5.12.13","v2.5.8"),("0.5.13.8","v3.1.7"),("0.5.8.10","")] {
             let listing=market(game,vec![]);
             let cards:Vec<_>=rows(&listing["items"]).iter().filter(|x|x["index"]==74).collect();
             assert_eq!(cards.len(),1);
             let a=cards[0];
             assert_eq!(text(a,"tag"),tag);
             assert_eq!(a["token"].is_string(),!tag.is_empty());
             if tag.is_empty(){continue;}
             assert!(upstream::permitted("mods",a));
             assert!(!upstream::permitted("beauty",a));
             assert!(text(a,"hint").contains("枫桦"));
             let mut forged=a.clone();
             forged["sha256"]=json!("0".repeat(64));
             assert!(!upstream::permitted("mods",&forged));
         }
     }
     #[test]
     fn reject_untrusted_inputs() {
        for name in ["../x","/etc/passwd","d:/x","a\\b","f:stream","CON.txt","x/../y","x./a","abc//x","a/lpt1.bin"] {
            assert!(checked_path(name).is_err(),"{name}");
        }
        assert!(handle("install",&json!({"token":"bogus"})).is_err());
        assert!(handle("install",&json!({"url":"https://example.com"})).is_err());
        assert!(game_repo("https://example.com").is_err());
        assert_eq!(lyra("dol-0.5.12.13-lyra-1.0.1a-besc-hikari-ucb-1207.zip").0,"besc-hikari-ucb");
    }
    #[test]
    fn zip_wrapper_and_collisions() -> Result<()> {
        for extra in ["wrap/img/test.png","wrap/degrees of lewdity.HTML","../outside"] {
            let temp=tempfile::tempdir()?;
            let path=temp.path().join("local.zip");
            let mut z=zip::ZipWriter::new(File::create(&path)?);
            for name in ["wrap/Degrees of Lewdity.html",extra] {
                z.start_file(name,zip::write::SimpleFileOptions::default())?;
                z.write_all(b"fixture")?;
            }
            drop(z.finish()?);
            let root=temp.path().canonicalize()?;
            let verified=inspect_zip("test",&path,Some(&root));
            if extra.ends_with(".png") {assert_eq!(verified?,Some(PathBuf::from("wrap")));}
            else {assert!(verified.is_err());}
        }
        Ok(())
    }
}

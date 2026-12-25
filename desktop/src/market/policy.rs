//! Signed feature switches; no remote commands, file operations, or client identity.
use super::*;
use ring::signature::{UnparsedPublicKey,ED25519};
use semver::Version;
static ACTIVE:Mutex<Option<V>>=Mutex::new(None);
static CHECK:Mutex<()>=Mutex::new(());
const PLATFORM:&str=if cfg!(target_os="android"){"android"}else{"windows"};
const FLAGS:[&str;5]=["games","beauty","mods","apk","repair"];
const MAX:u64=1_048_576;
fn now()->i64{chrono::Utc::now().timestamp()}
fn available(p:&V,k:&str,t:i64)->bool{
    p["verified"]==true && p["blocked"]==false && p[k]==true && p["issued"].as_i64().is_some_and(|a|a<=t) && p["expires"].as_i64().is_some_and(|b|b>t)
}
// GitHub owner/repo is case insensitive. Release tags and filenames are not.
fn asset_key(url: &str) -> Option<String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(
        r"^https://github\.com/([A-Za-z0-9-]{1,39}/[A-Za-z0-9_.-]{1,100})/releases/download/([^?#\\\s]+)$"
    ).unwrap());
    if url.len() > 1400 { return None; }
    let m = LINK.captures(url)?;
    if matches!(m[1].split('/').next_back()?, "." | "..") { return None; }
    let tail = &m[2];
    if tail.split('%').skip(1).any(|x| !x.get(..2).is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))) { return None; }
    let path = percent_decode_str(tail).decode_utf8().ok()?;
    if !path.contains('/') || path.split('/').any(|s| matches!(s, "" | "." | ".."))
        || path.contains(['?', '#', '\\']) || path.chars().any(char::is_control)
        || !matches!(path.rsplit_once('.')?.1.to_ascii_lowercase().as_str(), "zip" | "apk" | "modpack") {
        return None;
    }
    Some(format!("{}/{}", m[1].to_ascii_lowercase(), path))
}
fn validate(raw:&[u8],key:&[u8],time:i64,prior:&V)->Result<V>{
    ensure!(raw.len()<=MAX as usize,"目录过大");
    let env:V=serde_json::from_slice(raw)?;
    let payload=text(&env,"payload").as_bytes();
    let sig=hex::decode(text(&env,"signature"))?;
    UnparsedPublicKey::new(&ED25519,key).verify(payload,&sig).map_err(|_|anyhow!("签名无效"))?;
    let mut p:V=serde_json::from_slice(payload)?;
    ensure!(p["schema"]==1 && p["product"]=="dol-launcher" && p["platform"]==PLATFORM,"平台或格式错误");
    let issued=p["issued"].as_i64().context("缺少签发时间")?;
    let exp=p["expires"].as_i64().context("缺少截止时间")?;
    ensure!(issued>0 && issued<=time && exp>time && exp-issued<=7*86400,"目录不在有效期");
    let serial=p["serial"].as_u64().context("缺少序号")?;
    let old=prior["serial"].as_u64().context("历史序号无效")?;
    let fingerprint=hex::encode(Sha256::digest(payload));
    ensure!(serial>0 && (serial>old || (serial==old && prior["digest"]==fingerprint)),"拒绝旧目录或同序号变更");
    let min=Version::parse(text(&p,"minimum"))?;
    let latest=Version::parse(text(&p,"latest"))?;
    // The distribution suffix is a local build label, not an older prerelease for policy purposes.
    let app=env!("CARGO_PKG_VERSION");
    let current=Version::parse(app.strip_suffix("-Xmas").or_else(||app.strip_suffix("-fix")).unwrap_or(app))?;
    ensure!(min<=latest && FLAGS.iter().all(|k|p["features"][*k].is_boolean()),"无效的版本或开关");
    ensure!(p["catalog"].is_object(),"旧版资源目录无效");
    if let Some(value) = p.get_mut("blacklist") {
        let list = value.as_array_mut().context("黑名单格式错误")?;
        ensure!(list.len() <= 4096, "黑名单过大");
        for entry in list.iter_mut() {
            let key = entry.as_str().and_then(asset_key).context("黑名单地址无效")?;
            *entry = V::String(key);
        }
        list.sort_unstable_by(|a,b| a.as_str().cmp(&b.as_str()));
        ensure!(!list.windows(2).any(|w| w[0] == w[1]), "黑名单重复");
    }
    ensure!(p["master"].is_boolean() && p["maintenance"].is_boolean() && p["announcement"].as_str().is_some_and(|s|s.chars().count()<=300),"缺少管理策略");
    let blocked=current<min || p["maintenance"]==true || p["master"]!=true;
    for k in FLAGS {p[k]=json!(!blocked && p["features"][k]==true && (k!="apk" || PLATFORM=="android"));}
    p["verified"]=json!(true); p["blocked"]=json!(blocked); p["update"]=json!(latest>current); p["digest"]=json!(fingerprint);
    p["message"]=json!(if current<min{"请更新启动器，本地功能仍可使用"}else if p["maintenance"]==true{"在线服务维护中"}else if blocked{"管理员已暂停在线下载"}else if latest>current{"有新版启动器，请先备份存档再更新"}else if FLAGS.iter().all(|k|p[*k]!=true){"在线资源暂停，已安装版本和本地导入不受影响"}else if p.get("blacklist").is_some(){"自动获取已知来源，黑名单内附件除外。安装前请核对来源与授权。"}else{"自动获取上游版本，按分类开关控制。安装前请核对来源与授权。"});
    Ok(p)
}
fn fetch()->Result<V>{
    let key=hex::decode(option_env!("DOL_POLICY_PUBLIC_HEX").context("未配置发布公钥")?)?;
    ensure!(key.len()==32,"发布公钥无效");
    let url=format!("https://dol-launcher.pages.dev/policy/{PLATFORM}.json");
    let response=Client::builder().redirect(Policy::none()).timeout(Duration::from_secs(6)).build()?.get(url).header("Cache-Control","no-cache").send()?;
    ensure!(response.status().as_u16()==200,"目录暂不可用");
    let mut bytes=Vec::new(); response.take(MAX+1).read_to_end(&mut bytes)?;
    let mut db=crate::db()?;
    let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let name=format!("signed-catalog-v1:{PLATFORM}");
    let old:V=serde_json::from_str(&crate::setting(&tx,&name,r#"{"serial":0}"#)?)?;
    let p=validate(&bytes,&key,now(),&old)?;
    crate::set(&tx,&name,&json!({"serial":p["serial"],"digest":p["digest"]}).to_string())?;
    tx.commit()?;Ok(p)
}
pub(super) fn check()->Result<V>{
    let _guard=CHECK.try_lock().context("正在检查更新")?;

    match fetch(){
        Ok(mut p)=>{let mut guard=ACTIVE.lock();let changed=guard.as_ref().is_none_or(|old|old["digest"]!=p["digest"]);*guard=Some(p.clone());drop(guard);if changed{GAMES.lock().clear();}p.as_object_mut().unwrap().remove("catalog");p.as_object_mut().unwrap().remove("blacklist");Ok(p)},
        Err(_)=>{*ACTIVE.lock()=None;GAMES.lock().clear();Ok(json!({"verified":false,"blocked":true,"update":false,"minimum":"","latest":"","expires":0,"games":false,"beauty":false,"mods":false,"repair":false,"apk":false,"message":if option_env!("DOL_POLICY_PUBLIC_HEX").is_none(){"本地审核版未配置发布公钥，仅启用本地功能"}else{"更新目录不可用、已过期或未通过验证，仅启用本地功能"}}))}
    }
}
pub(super) fn enabled(k:&str)->bool{ACTIVE.lock().as_ref().is_some_and(|p|available(p,k,now()))}
pub(super) fn require(k:&str)->Result<()>{ensure!(enabled(k),"该在线功能暂停，请检查更新；本地功能不受影响");Ok(())}
fn matches(p:&V,k:&str,a:&V,t:i64)->bool{
    if !available(p,k,t) || !valid_hash(text(a,"sha256")){return false;}
    // Never accept a URL from the webview. Only allow a native-built asset from a known
    // repository or an exact pinned record. Legacy policies also pin bytes for matching URLs.
    if !upstream::permitted(k,a){return false}
    if let Some(list) = p["blacklist"].as_array() {
        if list.is_empty() { return true; }
        let Some(key) = asset_key(text(a,"url")) else { return false; };
        return list.binary_search_by(|e| e.as_str().unwrap_or_default().cmp(&key)).is_err();
    }
    let Some(map)=p["catalog"].as_object()else{return false};
    for item in map.values().flat_map(rows).flat_map(|r|rows(&r["assets"])) {
        if item["browser_download_url"]==a["url"] {
            return item["name"]==a["file"] && item["size"]==a["size"] && item["digest"]==format!("sha256:{}",text(a,"sha256"));
        }
    }
    true
}
pub(super) fn permits(k:&str,a:&V)->bool{ACTIVE.lock().as_ref().is_some_and(|p|matches(p,k,a,now()))}
pub(super) fn authorize(k:&str,a:&V)->Result<()>{ensure!(permits(k,a),"附件已被屏蔽、权限暂停或校验信息不符");Ok(())}
#[cfg(test)] mod tests{
    use super::*;
    use ring::signature::{Ed25519KeyPair,KeyPair};
    #[test]
    fn bundled_links_are_addressable() {
        for list in SNAPSHOT.as_object().unwrap().values().chain(std::iter::once(&*PINNED)) {
            for asset in rows(list) {
                assert!(asset_key(text(asset, "url")).is_some());
            }
        }
        let snapshot: V = serde_json::from_str(include_str!("../../resources/releases.json")).unwrap();
        for asset in snapshot.as_object().unwrap().values().flat_map(rows).flat_map(|r| rows(&r["assets"])) {
            let url = text(asset, "browser_download_url");
            if url.ends_with(".zip") || url.ends_with(".apk") {
                assert!(asset_key(url).is_some());
            }
        }
    }
    #[test]fn signed_policy_boundaries(){
        let pair=Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let signer=Ed25519KeyPair::from_pkcs8(pair.as_ref()).unwrap();
        let key=signer.public_key().as_ref();
        let sign=|p:&V|{let s=p.to_string(); json!({"payload":s,"signature":hex::encode(signer.sign(s.as_bytes()))}).to_string().into_bytes()};
        let mut p=json!({"product":"dol-launcher","schema":1,"serial":2,"platform":PLATFORM,"issued":100,"expires":200,"minimum":"0.0.1","latest":"5.0.0","master":true,"maintenance":false,"announcement":"","features":{"beauty":false,"games":false,"mods":true,"repair":false,"apk":false},"catalog":{"sample":[{"tag_name":"a","assets":[{"name":"DoL-Hotkeys-demo.mod.zip","size":12,"browser_download_url":"https://github.com/Quqooo/DoL-Hotkeys/releases/download/a/DoL-Hotkeys-demo.mod.zip","digest":format!("sha256:{}","a".repeat(64)),"scopes":["mods"]}]}]}});
        let old=json!({"serial":1});let good=sign(&p);let checked=validate(&good,key,150,&old).unwrap();
        assert_eq!(checked["update"],true);assert_eq!(checked["blocked"],false);
        let mut a=json!({"tag":"a","file":"DoL-Hotkeys-demo.mod.zip","url":"https://github.com/Quqooo/DoL-Hotkeys/releases/download/a/DoL-Hotkeys-demo.mod.zip","size":12,"sha256":"a".repeat(64)});
        assert!(matches(&checked,"mods",&a,150));assert!(!matches(&checked,"games",&a,150));assert!(!matches(&checked,"mods",&a,200));
        let mut auto=p.clone();auto["catalog"]=json!({});auto["minimum"]=json!("0.2.1");auto["latest"]=json!("0.2.1");
        let allow=validate(&sign(&auto),key,150,&old).unwrap();assert_eq!(allow["update"],false);assert!(!allow["blocked"].as_bool().unwrap());
        assert!(matches(&allow,"mods",&a,150));assert!(!matches(&allow,"beauty",&a,150));assert!(!matches(&allow,"mods",&a,201));
        let mut modern=p.clone();
        modern["blacklist"]=json!([]);
        let open=validate(&sign(&modern),key,150,&old).unwrap();
        assert!(matches(&open,"mods",&a,150));
        let url=text(&a,"url");
        modern["blacklist"]=json!([url.replace("Quqooo","quqooo").replace("/a/","/%61/")]);
        let closed=validate(&sign(&modern),key,150,&old).unwrap();
        assert!(!matches(&closed,"mods",&a,150));
        let mut sibling=a.clone();
        sibling["tag"]=json!("A"); sibling["url"]=json!(url.replace("/a/","/A/"));
        assert!(matches(&closed,"mods",&sibling,150));
        assert!(!matches(&closed,"mods",&sibling,200));
        assert!(!matches(&closed,"beauty",&sibling,150));
        for bad in [V::Null,json!([url,url]),json!(["https://github.com/"]),json!([url.to_owned()+"?x"]),json!([url.replace("/a/","/%2e%2e/")])] {
            modern["blacklist"]=bad;
            assert!(validate(&sign(&modern),key,150,&old).is_err());
        }
        let mut rogue=a.clone();rogue["url"]=json!("https://example.org/evil");assert!(!matches(&allow,"mods",&rogue,150));
        a["sha256"]=json!("b".repeat(64));assert!(!matches(&checked,"mods",&a,150));
        for t in [99,200]{assert!(validate(&good,key,t,&old).is_err());}
        for prior in [json!({"serial":3}),json!({"serial":2,"digest":"other"})]{assert!(validate(&good,key,150,&prior).is_err());}
        assert!(validate(&good,&[0;32],150,&old).is_err());
        let bad=String::from_utf8(good).unwrap().replace("DoL-Hotkeys-demo.mod.zip","DoL-Hotkeys-demo.mod.bin");assert!(validate(bad.as_bytes(),key,150,&old).is_err());
        for (field,off) in [("master",false),("maintenance",true)]{let mut x=p.clone();x[field]=json!(off);let locked=validate(&sign(&x),key,150,&old).unwrap();assert!(locked["blocked"]==true && locked["mods"]==false);}
        p["minimum"]=json!("4.0.0");let blocked=validate(&sign(&p),key,150,&old).unwrap();assert_eq!(blocked["blocked"],true);assert_eq!(blocked["mods"],false);
        p["platform"]=json!("wrong");assert!(validate(&sign(&p),key,150,&old).is_err());
    }
    #[test] fn no_policy_no_online_actions(){
        for op in ["network_test","catalog","downloadMod","repairChs","downloadApk","openInstaller","install"]{assert!(handle(op,&json!({"token":"test"})).is_err());}
        let index=handle("market",&json!({"refresh":true})).unwrap();
         assert_eq!(index["offline"],true);
         assert_eq!(rows(&index["items"]).len(),rows(&WIKI["items"]).len());
         assert!(rows(&index["items"]).iter().all(|x|x.get("token").is_none() && x.get("url").is_none() && x.get("link").is_none()));
        assert!(handle("install",&json!({"path":"invalid"})).unwrap_err().to_string().contains("本机"));
    }
}

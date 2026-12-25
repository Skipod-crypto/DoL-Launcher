//! A signed, non-expired feature switch is required even for cached listings.
//! Only the native catalogue builders can select a repository or create a token.
use super::*;
type Cache = HashMap<String,(Instant,V)>;
static CACHE:LazyLock<Mutex<Cache>>=LazyLock::new(Default::default);
static BUNDLED:LazyLock<V>=LazyLock::new(||serde_json::from_str(include_str!("../../resources/releases.json")).expect("release snapshot"));

fn known(repo:&str)->bool {
    BASE.iter().any(|b|b.1==repo) || ["lyra","vanilla","chs"].iter().any(|k|game_repo(k).is_ok_and(|r|r==repo))
}
fn check_scope(repo:&str,purpose:&str)->Result<()> {
    ensure!(known(repo),"不是预设发行来源");
    match purpose {
        "catalog"=>ensure!(policy::enabled("games") || (cfg!(target_os="android") && policy::enabled("apk") && repo!=game_repo("vanilla")?),"当前来源下载权限未开启"),
        "market"=>ensure!(BASE.iter().any(|b|b.1==repo && policy::enabled(group(b.0))),"当前模组分类已停用"),
        "repair" if repo==CHS=>policy::require("repair")?,
        _=>bail!("不支持的发行目录请求"),
    }Ok(())
}
fn fetch(repo:&str)->Result<V>{
    let cfg=network::config()?;
    let resp=network::http(&cfg)?.get(format!("https://api.github.com/repos/{repo}/releases?per_page=6"))
        .timeout(Duration::from_secs(12)).send().map_err(|_|anyhow!("无法连接发行源，请检查网络"))?;
    if matches!(resp.status().as_u16(),403|429){bail!("发行源暂时限流，请稍后重试")}
    ensure!(resp.status().as_u16()==200,"发行源返回 {}",resp.status().as_u16());
    let mut buf=Vec::new();resp.take((8<<20)+1).read_to_end(&mut buf)?;
    ensure!(buf.len()<=8<<20,"版本信息过大");
    let raw:V=serde_json::from_slice(&buf).context("版本信息格式错误")?;
    ensure!(raw.is_array()&&rows(&raw).len()<=6,"版本列表异常");
    let mut out=vec![];
    for r in rows(&raw){
        if r["draft"]!=false || text(r,"tag_name").is_empty(){continue}
        let assets:Vec<_>=rows(&r["assets"]).iter().filter(|a|a["state"]=="uploaded").map(|a|json!({"name":a["name"],"size":a["size"],"digest":a["digest"],"browser_download_url":a["browser_download_url"]})).collect();
        out.push(json!({"tag_name":r["tag_name"],"published_at":r["published_at"],"prerelease":r["prerelease"],"assets":assets,"catalog_source":"实时发行源"}));
    }
    Ok(V::Array(out))
}
pub(super) fn releases(repo:&str,purpose:&str,force:bool)->Result<V>{
    check_scope(repo,purpose)?;
    if !force {if let Some((at,rows))=CACHE.lock().get(repo){if at.elapsed()<Duration::from_secs(120){return Ok(rows.clone());}}}
    let result=fetch(repo);
    check_scope(repo,purpose)?;
    match result {
        Ok(data)=>{CACHE.lock().insert(repo.to_owned(),(Instant::now(),data.clone()));Ok(data)},
        Err(err)=>{
            if purpose=="market" {return Err(err)}
            let mut list=BUNDLED[repo].clone();
            if rows(&list).is_empty(){return Err(err)}
            for rel in list.as_array_mut().unwrap(){rel["catalog_source"]=json!("联网失败 · 内置版本快照 2026-12-21");}
            Ok(list)
        }
    }
}
pub(super) fn permitted(scope:&str,a:&V)->bool {
    if !valid_hash(text(a,"sha256")){return false}
    let url=text(a,"url");let Some(tail)=url.strip_prefix("https://github.com/")else{return false};
    let Some((repo,_))=tail.split_once("/releases/download/")else{return false};
    let file=text(a,"file");let low=file.to_ascii_lowercase();
    let part=repo==CHS && (file.starts_with("ModI18N-")||file.starts_with("GameOriginalImagePack-")) && file.ends_with(".mod.zip");
    let game_source=["lyra","chs","vanilla"].iter().any(|k|game_repo(k).is_ok_and(|r|r==repo));
    match scope {
        "games" if part=>valid_asset(a,repo,true),
        "games"=>game_source && valid_asset(a,repo,false) && !low.ends_with(".mod.zip") && !low.contains("imagepack") && (if game_repo("lyra").ok()==Some(repo){low.starts_with("dol-") && low.contains("-lyra-")}else{low.contains("modloader")}),
        "apk"=>cfg!(target_os="android") && game_source && low.ends_with(".apk") && valid_asset(a,repo,false),
        "repair"=>part && valid_asset(a,repo,true),
        "mods"|"beauty"=>{
            if !valid_asset(a,repo,true){return false}
            let from_base=BASE.iter().any(|b|b.1==repo && group(b.0)==scope && if b.0=="ucb"{file==b.3}else{file.starts_with(b.3)&&file.ends_with(".mod.zip")});
            from_base || rows(&PINNED).iter().any(|p|p["url"]==url && p["repo"]==repo && p["sha256"]==a["sha256"] && p["size"]==a["size"] && p["index"].as_u64().is_some_and(|i|wiki_scope(i as usize)==scope))
        }
        _=>false,
    }
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn built_in_boundaries(){
        assert!(!known("foo/bar"));assert!(!permitted("mods",&json!({"url":"https://example.org/evil"})));
        let list=market("0.5.12.13",vec![]);let mut counts=[0,0];
        for a in rows(&list["items"]).iter().filter(|x|x["token"].is_string()){
            let sc=group(text(a,"key"));assert!(permitted(sc,a),"{} {}",sc,a["file"]);
            assert!(!permitted(if sc=="mods"{"beauty"}else{"mods"},a));counts[usize::from(sc=="beauty")]+=1;
        }
        assert_eq!(counts.iter().sum::<usize>(),39);eprintln!("0.5.12.13: {} mods, {} visual",counts[0],counts[1]);
    }
    #[test]fn bundled_catalogues(){
        for key in ["lyra","vanilla","chs"]{
            let repo=game_repo(key).unwrap();let data=&BUNDLED[repo];assert!(!rows(data).is_empty());
            let listing=release_catalog(key,data,false).unwrap();let total:usize=rows(&listing).iter().map(|r|rows(&r["assets"]).len()).sum();
            assert!(total>0,"{key}");eprintln!("{key}: {total} ZIP choices");
            for a in GAMES.lock().values().filter(|a|a["source"]==key){assert!(permitted("games",a));for part in rows(&a["parts"]){assert!(permitted("games",part));assert!(permitted("repair",part));}}
        }
    }
    #[test]#[ignore="isolated, reads public release metadata only"]
    fn online_catalogue()->Result<()>{
        let temp=tempfile::tempdir()?;crate::init(temp.path().join("fixture"))?;
        let status=policy::check()?;ensure!(status["games"]==true && status["blocked"]==false && status["update"]==false,"线上策略不可用：{}",status["message"]);
        eprintln!("verified signed switch #{}",status["serial"]);
        for source in ["vanilla","chs","lyra"]{
            let list=handle("catalog",&json!({"source":source}))?;
            let n:usize=rows(&list).iter().map(|r|rows(&r["assets"]).len()).sum();
            ensure!(n>0,"空目录 {source}");eprintln!("{source}: {} assets / {}",n,list[0]["catalog_source"]);
        }
        let root=temp.path().join("game");
         fs::create_dir(&root)?;
         fs::write(root.join(HTML),"StartConfig.version = '0.5.12.13'; window.modDataValueZipList=[]")?;
         let v=crate::register(&root,"Fixture","external","","")?;
         let m=handle("market",&json!({"id":v["id"]}))?;
         ensure!(m["wikiCount"]==107,"索引错误");
         ensure!(rows(&m["items"]).iter().any(|a|a["index"]==74 && a["token"].is_string() && a.get("url").is_none()),"枯木逢春缺少匹配项");
         Ok(())
    }
}

//! Metadata is fetched from a fixed upstream. Downloads must match the expected size and hash.
use super::*;
use reqwest::header::{CONTENT_RANGE, RANGE};

const PUBLIC: &str = "https://gh-proxy.com/";
const ALT: &str = "https://gh-proxy.org/";
// Enable only after the operator has deployed and verified relay/.
const WORKER: &str = "";
static BEST: Mutex<Option<(Instant, bool, &'static str)>> = Mutex::new(None);
#[cfg(test)]
static SEED: LazyLock<V> = LazyLock::new(|| serde_json::from_str(include_str!("../../tests/fixtures/release-seed.json")).expect("release seed"));

fn normalize(v: &V) -> Result<V> {
    let mut cfg = json!({"mode":"auto","proxy":cfg!(windows),"limit":4,"custom":"",
        "cache":true,"fallback":true,"resume":true,"worker":!WORKER.is_empty(),
        "mirrors":["gh-proxy.com","gh-proxy.org"]});
    ensure!(v.is_object(), "无效网络设置");
    for k in ["mode","proxy","limit","custom","cache","fallback","resume"] {
        if let Some(value) = v.get(k) {
            ensure!(std::mem::discriminant(value)==std::mem::discriminant(&cfg[k]), "设置类型错误：{k}");
            cfg[k]=value.clone();
        }
    }
    if !cfg!(windows) { cfg["proxy"]=json!(false); }
    ensure!(matches!(cfg["limit"].as_u64(),Some(1..=4)),"并发数仅限 1–4");
    let mode = text(&cfg,"mode");
    ensure!(matches!(mode,"auto"|"github"|"public"|"gh-proxy.org"|"custom") || (mode=="worker" && !WORKER.is_empty()),"未知或未启用的线路");
    let raw = text(&cfg,"custom").trim();
    ensure!(!raw.is_empty() || mode!="custom","请填写加速域名");
    if !raw.is_empty() {
        let u=url::Url::parse(raw).context("请填写 HTTPS 域名")?;
        let domain=u.domain().context("只允许 HTTPS 公网域名")?;
        let host=domain.to_ascii_lowercase();
        ensure!(host.len()<=253 && host.contains('.') && host.split('.').all(|s| !s.is_empty() && s.len()<=63 && !s.starts_with('-') && !s.ends_with('-') && s.bytes().all(|c|c.is_ascii_alphanumeric() || c==b'-'))
            && !matches!(host.rsplit('.').next(),Some("local"|"localhost"|"internal"|"lan"|"home"))
            && raw.strip_suffix('/').unwrap_or(raw).eq_ignore_ascii_case(&format!("https://{host}")),"只允许 HTTPS 域名根地址，不含端口、账号、路径或参数");
        cfg["custom"]=json!(format!("https://{host}/"));
    }
    Ok(cfg)
}

pub(super) fn config() -> Result<V> {
    #[cfg(test)]
    if crate::DATA.get().is_none() {return normalize(&json!({}));}
    normalize(&serde_json::from_str(&crate::setting(&crate::db()?,"network.v1","{}")?)?)
}

pub(super) fn handle(op:&str,b:&V)->Result<V> {
    match op {
        "network_get" => config(),
        "network_set" => {
            let cfg=normalize(&b["config"])?;
            crate::set(&crate::db()?,"network.v1",&cfg.to_string())?;
            Ok(cfg)
        },
        "network_test" => bail!("外部测速已暂停"),
        _=>bail!("未知网络操作"),
    }
}

pub(super) fn http(cfg:&V)->Result<Client> {
    let mut builder=Client::builder().user_agent(concat!("DoL-Launcher/",env!("CARGO_PKG_VERSION"))).https_only(true)
        .connect_timeout(Duration::from_secs(7)).timeout(Duration::from_secs(18))
        .redirect(Policy::custom(|r| {
            let u=r.url();
            let allowed=matches!(u.host_str(),Some("github.com"|"api.github.com"|"release-assets.githubusercontent.com"|"objects.githubusercontent.com"|"github-releases.githubusercontent.com"));
            if allowed && u.scheme()=="https" && u.port().is_none() && u.username().is_empty() && u.password().is_none() && r.previous().len()<6 { r.follow() }
            else { r.error("不允许的发行附件跳转") }
        }));
    if cfg["proxy"]!=true {builder=builder.no_proxy();}
    Ok(builder.build()?)
}

#[cfg(test)]
fn usable(repo:&str, list:&V)->bool {
    !rows(list).is_empty() && rows(list).len()<=6 && rows(list).iter().any(|r| {
        r["draft"]!=true && rows(&r["assets"]).iter().any(|a| {
            let asset=attachment(r,a);
            valid_asset(&asset,repo,false) && valid_hash(text(&asset,"sha256"))
        })
    })
}

#[cfg(test)]
fn cached(repo:&str,record:&V,now:i64)->Option<V> {
    let age=now.checked_sub(record["timestamp"].as_i64()?)?;
    if record["repo"]!=repo || !(0..=30*86400).contains(&age) || !usable(repo,&record["data"]) {return None;}
    Some(record["data"].clone())
}

type Route<'a>=(&'static str,&'a str);
fn recent(cfg:&V)->Option<&'static str> {
    BEST.lock().as_ref().filter(|(at,p,_)|at.elapsed().as_secs()<900 && *p==(cfg["proxy"]==true)).map(|v|v.2)
}
fn routes(cfg:&V, testing:bool)->Vec<Route<'_>> {
    let mut all=vec![("GitHub",""),("gh-proxy.org",ALT),("gh-proxy.com",PUBLIC)];
    if !WORKER.is_empty() {all.push(("Cloudflare",WORKER));}
    if !text(cfg,"custom").is_empty() && (testing || cfg["mode"]=="custom") {all.push(("自定义",text(cfg,"custom")));}
    if testing {return all;}
    let preferred=match text(cfg,"mode") {
        "custom"=>"自定义", "public"=>"gh-proxy.com", "worker"=>"Cloudflare",
        "gh-proxy.org"=>"gh-proxy.org",
        "auto"=>recent(cfg).unwrap_or("GitHub"),
        _=>"GitHub",
    };
    all.sort_by_key(|r|r.0!=preferred);
    if cfg["fallback"]==false {all.truncate(1);}
    all
}

// Race only small samples. Never write a sample to the destination or trust it
// as a digest. An unavailable Range endpoint can still serve the full file.
fn choose(cfg:&V,c:&Client,id:&str,url:&str,size:u64,order:&mut [Route<'_>]) {
    if cfg["mode"]!="auto" || order.len()<2 || size<1<<20 || recent(cfg).is_some() {return;}
    progress(id,json!({"status":"connecting","message":"正在比较线路","route":"智能选择","total":size,"done":0,"percent":0}));
    let (tx,rx)=std::sync::mpsc::channel();
    for &(name,prefix) in order.iter() {
        let url=format!("{prefix}{url}");let c=c.clone();let tx=tx.clone();
        let _=thread::Builder::new().name("dol-sample".into()).spawn(move || {
            let Ok(r)=c.get(url).header(RANGE,"bytes=0-65535").timeout(Duration::from_secs(5)).send() else{return};
            let good=match r.status().as_u16(){
                200=>r.content_length()==Some(size),
                206=>r.headers().get(CONTENT_RANGE).and_then(|v|v.to_str().ok())==Some(format!("bytes 0-65535/{size}").as_str()),
                _=>false,
            };
            if !good {return;}
            let start=Instant::now();let mut reader=r.take(65536);let mut buf=[0;8192];
            while reader.limit()>0 && start.elapsed().as_secs()<5 {
                if !matches!(reader.read(&mut buf),Ok(n) if n>0){return;}
            }
            if reader.limit()==0 {let _=tx.send(name);}
        });
    }
    drop(tx);
    if let Ok(first)=rx.recv_timeout(Duration::from_secs(5)){order.sort_by_key(|r|r.0!=first);}
}

fn offset(status:u16, range:Option<&str>, requested:u64,size:u64)->Result<u64>{
    if status==200 && range.is_none(){return Ok(0);}
    ensure!(status==206 && requested>0 && requested<size && range==Some(format!("bytes {requested}-{}/{size}",size-1).as_str()),"续传范围不符");
    Ok(requested)
}

fn receive(id:&str, mut reader:impl Read, file:&mut File, size:u64, start:u64, expected:&str)->Result<bool>{
    file.set_len(start)?;file.seek(SeekFrom::Start(start))?;
    let begin=Instant::now();let mut last=begin;
    let mut buf=vec![0u8;256<<10];let mut done=start;
    progress(id,json!({"status":"downloading","done":start,"percent":100*start/size}));
    loop {
        let n=match reader.read(&mut buf){Ok(0)=>break,Ok(n)=>n,Err(_)=>return Ok(false)};
        done+=n as u64;ensure!(done<=size,"附件超过发行大小，已中止");
        file.write_all(&buf[..n])?;
        if last.elapsed()>=Duration::from_millis(120) || done==size {
            progress(id,json!({"done":done,"percent":100*done/size,"speed":(done-start) as f64/begin.elapsed().as_secs_f64().max(0.001)}));
            last=Instant::now();
        }
    }
    if done!=size {return Ok(false);}
    progress(id,json!({"status":"verifying","message":"校验发行附件"}));
    file.sync_all()?;file.rewind()?;
    let mut h=Sha256::new();
    ensure!(io::copy(file,&mut h)?==size && hex::encode(h.finalize()).eq_ignore_ascii_case(expected),"SHA-256 校验失败，已停止安装");
    Ok(true)
}

pub(super) fn transfer(id:&str,a:&V,dst:&Path)->Result<()> {
    let expected=text(a,"sha256");
    ensure!(valid_hash(expected),"缺少可信 SHA-256，请从作者页面手动获取");
    let size=a["size"].as_u64().context("无效的附件大小")?;
    let cfg=config()?;let c=http(&cfg)?;
    let mut failures=Vec::new();
    let mut order=routes(&cfg,false);
    choose(&cfg,&c,id,text(a,"url"),size,&mut order);
    for (label,prefix) in order {
        let mut stage=tempfile::NamedTempFile::new_in(dst.parent().context("无效的目标目录")?)?;
        let url=format!("{prefix}{}",text(a,"url"));
        let mut reason="连接中断".to_owned();
        for attempt in 0..=usize::from(cfg["resume"]==true) {
            let n=stage.as_file().metadata()?.len();
            let requested=if n<size {n}else{0};
            progress(id,json!({"status":"connecting","name":a["file"],"total":size,"done":requested,"speed":0,"percent":100*requested/size,"route":label,"message":if attempt>0 {"断线重试"}else{"正在连接"}}));
            let mut req=c.get(&url);
            if requested>0 {req=req.header(RANGE,format!("bytes={requested}-"));}
            let resp=match req.send(){Ok(r)=>r,Err(e)=>{reason=e.without_url().to_string();break;}};
            if !resp.status().is_success() {reason=resp.status().to_string();break;}
            let start=offset(resp.status().as_u16(),resp.headers().get(CONTENT_RANGE).map(|v|v.to_str()).transpose()?,requested,size)?;
            ensure!(resp.content_length().is_none_or(|len|len==size-start),"服务器返回的附件大小不符");
            if receive(id,resp,stage.as_file_mut(),size,start,expected)? {
                stage.persist_noclobber(dst).map_err(|e|e.error)?;
                if cfg["mode"]=="auto" { *BEST.lock()=Some((Instant::now(),cfg["proxy"]==true,label)); }
                #[cfg(test)] eprintln!("verified via {label}: {size} bytes");
                return Ok(())
            }
        }
        failures.push(format!("{label}：{reason}"));
    }
    bail!("下载未完成，{}",failures.join("；"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_explicit_mirrors() ->Result<()> {
        for bad in ["http://a.org","https://127.0.0.1","https://[::1]","https://a.local","https://evil.org@a.org","https://a.org?q","https://a.org/x","https://a.org:8888"] {
            assert!(normalize(&json!({"mode":"custom","custom":bad})).is_err());
        }
        let cfg=normalize(&json!({"mode":"custom","custom":"https://mirror.example.org","fallback":false}))?;
        assert_eq!(routes(&cfg,false),vec![("自定义","https://mirror.example.org/")]);
        let cfg=normalize(&json!({"mode":"public"}))?;
        assert_eq!(routes(&cfg,false)[0].1,PUBLIC);assert_eq!(routes(&cfg,false)[1].1,"");
        let cfg=normalize(&json!({"mode":"gh-proxy.org","fallback":false,"mirrors":["unknown"]}))?;
        assert_eq!(routes(&cfg,false),vec![("gh-proxy.org",ALT)]);
        assert_eq!(cfg["mirrors"],json!(["gh-proxy.com","gh-proxy.org"]));
        let cfg=normalize(&json!({"mode":"github","fallback":false}))?;
        assert_eq!(routes(&cfg,false),vec![("GitHub","")]);
        assert!(normalize(&json!({"limit":5})).is_err());Ok(())
    }
    #[test] fn interrupted_and_corrupt() ->Result<()> {
        let mut f=tempfile::tempfile()?;let hash=sha("abcdef");
        assert!(!receive("",&b"abc"[..],&mut f,6,0,&hash)?);
        assert_eq!(offset(206,Some("bytes 3-5/6"),3,6)?,3);
        assert!(offset(206,Some("bytes 1-5/6"),3,6).is_err());
        assert!(receive("",&b"def"[..],&mut f,6,3,&hash)?);
        assert!(receive("",&b"abcdeg"[..],&mut f,6,0,&hash).is_err());
        assert!(receive("",&b"abcdefg"[..],&mut f,6,0,&hash).is_err());
        assert!(receive("",&b"abcdef"[..],&mut f,6,offset(200,None,3,6)?,&hash)?);Ok(())
    }
    #[test] fn cache_expiry_and_seed()->Result<()> {
        for key in ["lyra","vanilla","chs"] {
            let repo=game_repo(key)?;
            let record=json!({"repo":repo,"timestamp":100,"data":SEED[repo]});
            assert!(cached(repo,&record,101).is_some(),"{repo}");
            assert!(cached(repo,&record,99).is_none());assert!(cached(repo,&record,31*86400).is_none());
            assert!(cached("other/repo",&record,100).is_none());
        } Ok(())
    }
}

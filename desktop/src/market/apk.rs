//! Only the web payload is imported. Independent installation instead hands
//! the original, digest-checked APK to Android and never registers a game.
use super::*;

const ENTRY: &str = "assets/www/index.html";
const DIRS: [&str; 5] = ["img/", "audio/", "fonts/", "css/", "js/"];

pub(super) fn extract(id: &str, src: &Path, root: &Path) -> Result<()> {
    let mut file = File::open(src)?;
    let size = file.metadata()?.len();
    ensure!((1..=GAME_LIMIT).contains(&size), "APK 大小不合法");
    let count = entry_count(&mut file, size)?;
    ensure!((1..=150_000).contains(&count), "APK 文件数量不合法");
    file.rewind()?;
    let mut archive = ZipArchive::new(file)?;
    ensure!(archive.len() as u64 == count, "APK 文件目录重复或不完整");
    ensure!(archive.by_name("AndroidManifest.xml")?.size() > 0, "APK 清单为空");
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    let mut total = 0u64;
    let mut entry_found = false;
    for i in 0..archive.len() {
        let item = archive.by_index_raw(i)?;
        let Some(rel) = item.name().strip_prefix("assets/www/") else { continue };
        if item.is_dir() { continue; }
        let target = if item.name() == ENTRY {
            ensure!((1..=512 << 20).contains(&item.size()), "游戏入口大小无效");
            entry_found = true;
            PathBuf::from(HTML)
        } else {
            if !DIRS.iter().any(|prefix| rel.starts_with(prefix)) { continue; }
            checked_path(rel)?
        };
        ensure!(matches!(item.unix_mode().unwrap_or(0) & 0o170000, 0 | 0o100000), "APK 中包含链接或特殊文件");
        ensure!(seen.insert(target.to_string_lossy().to_lowercase()), "APK 内有重复资源");
        ensure!(item.size() <= (6u64 << 30) - total, "APK 展开过大");
        total += item.size();
        selected.push((i,target));
    }
    ensure!(entry_found, "此 APK 没有受支持的网页入口，请改选 ZIP 或独立安装");
    let mut done = 0u64;
    progress(id, json!({"status":"extracting","message":"提取 APK 网页资源","done":0,"total":total,"percent":0}));
    for (index,rel) in selected {
        let path = root.join(rel);
        let parent = path.parent().context("无效资源目录")?;
        fs::create_dir_all(parent)?;
        ensure!(parent.canonicalize()?.starts_with(root), "APK 路径越界");
        let mut item = archive.by_index(index)?;
        let expected = item.size();
        let mut output = File::create_new(path)?;
        let written = io::copy(&mut (&mut item).take(expected+1), &mut output)?;
        ensure!(written == expected, "APK 资源长度不符");
        done += written;
        if index % 128 == 0 || done == total {
            progress(id, json!({"done":done,"percent":100*done/total}));
        }
    }
    let mut head = Vec::new();
    File::open(root.join(HTML))?.take(65536).read_to_end(&mut head)?;
    ensure!(String::from_utf8_lossy(&head).to_ascii_lowercase().contains("<title>degrees of lewdity</title>"), "未识别出 DoL 网页游戏，请检查来源");
    Ok(())
}

#[cfg(target_os="android")]
pub(super) fn start_download(body: &V) -> Result<V> {
    let token = text(body,"token");
    let asset = GAMES.lock().get(token).cloned().context("请先获取 APK 发行目录")?;
    let repo = game_repo(text(&asset,"source"))?;
    ensure!(asset["is_apk"] == true && valid_asset(&asset,repo,false) && valid_hash(text(&asset,"sha256")), "仅允许已核验的上游 APK");
    policy::authorize("apk",&asset)?;
    spawn(format!("apk:{token}"),move |task| {
        let folder = crate::data().join("apk-downloads");
        fs::create_dir_all(&folder)?;
        ensure!(folder.canonicalize()? == folder, "安装包目录异常");
        let staging = tempfile::tempdir_in(&folder)?;
        let tmp = staging.path().join("package.apk");
        scoped_download("apk",task,&asset,repo,false,&tmp)?;
        let dst = folder.join(format!("{task}.apk"));
        ensure!(!dst.try_exists()?, "安装包编号冲突");
        fs::rename(tmp,dst)?;
        Ok(json!({"apk":true,"source":asset["source"],"sha256":asset["sha256"],"size":asset["size"]}))
    })
}

#[cfg(target_os="android")]
pub(super) fn installer(body: &V) -> Result<V> {
    let task = text(body,"task");
    ensure!(task.len()==32 && task.bytes().all(|b| b.is_ascii_hexdigit()), "无效的安装任务");
    let result = TASKS.lock().get(task).cloned().context("下载记录已失效，请重新下载")?;
    ensure!(result["status"]=="complete" && result["apk"]==true && valid_hash(text(&result,"sha256")), "APK 尚未校验完成");
    let token = text(&result,"job").strip_prefix("apk:").context("缺少 APK 下载令牌")?;
    ensure!(GAMES.lock().get(token).is_some_and(|a|a["is_apk"]==true && a["sha256"]==result["sha256"] && policy::permits("apk",a)),"安装授权已过期，请重新获取目录");
    let path = crate::data().join("apk-downloads").join(format!("{task}.apk"));
    ensure!(path.canonicalize()?==path && path.is_file(), "安装包路径异常");
    let mut file=File::open(&path)?;
    ensure!(Some(file.metadata()?.len())==result["size"].as_u64(),"安装包长度已变化");
    let mut hash=Sha256::new();
    io::copy(&mut file,&mut hash)?;
    let digest=hex::encode(hash.finalize());
    ensure!(digest.eq_ignore_ascii_case(text(&result,"sha256")), "安装包校验不符，请重新下载");
    Ok(json!({"path":path,"source":result["source"],"sha256":digest}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mobile_catalog_and_desktop_fallback() -> Result<()> {
        let tag="v0.5.12.13-chs-1.0.1a";
        let asset=|name:&str,digest:&str| json!({"name":name,"digest":digest,"size":100,"browser_download_url":format!("https://github.com/{CHS}/releases/download/{tag}/{name}")});
        let hash=format!("sha256:{}","a".repeat(64));
        let rels=json!([{"tag_name":tag,"assets":[asset("DoL-ModLoader-0.5.12.13.zip",&hash),asset("DoL-ModLoader-0.5.12.13.APK",&hash),asset("DoL-ModLoader-0.5.12.13-polyfill.apk","")]}]);
        let desktop=release_catalog("chs",&rels,false)?;
        assert_eq!(rows(&desktop[0]["assets"]).len(),1);
        let android=release_catalog("chs",&rels,true)?;
        let a=rows(&android[0]["assets"]);
        assert_eq!(a.len(),2);assert_eq!(a[0]["is_apk"],true);assert_eq!(a[1]["is_apk"],false);
        assert_eq!(a[0]["apk_size"],100);assert!(a[0]["size"].as_u64().unwrap()>100);
        assert!(!valid_for(&a[0],CHS,true,true));
        Ok(())
    }
    #[test]
    fn isolated_payload() -> Result<()> {
        for extra in ["assets/www/img/ok.png","assets/www/img/../../outside","assets/www/img/evil:stream"] {
            let temp=tempfile::tempdir()?;let file=temp.path().join("sample.APK");
            let mut z=zip::ZipWriter::new(File::create(&file)?);
            for name in ["AndroidManifest.xml",ENTRY,"classes.dex","assets/www/cordova.js",extra] {
                z.start_file(name,zip::write::SimpleFileOptions::default())?;
                z.write_all(b"<title>Degrees of Lewdity</title>")?;
            }
            drop(z.finish()?);
            let root=temp.path().join("out");fs::create_dir(&root)?;
            let result=extract("test",&file,&root.canonicalize()?);
            if extra.ends_with("ok.png") {result?;assert!(root.join(HTML).is_file() && root.join("img/ok.png").is_file());}
            else {assert!(result.is_err());}
            assert!(!root.join("cordova.js").exists() && !root.join("classes.dex").exists() && !temp.path().join("outside").exists());
        }
        Ok(())
    }
    #[test]
    #[ignore="requires isolated verified upstream APK samples"]
    fn upstream_apk() -> Result<()> {
        let temp=tempfile::tempdir()?;
        crate::init(temp.path().join("sandbox"))?;
        let samples=PathBuf::from(std::env::var("DOL_APK_FIXTURES")?);
        let mut ports=HashSet::new();
        for ent in fs::read_dir(samples)? {
            let file=ent?.path();if !file.extension().is_some_and(|s|s.eq_ignore_ascii_case("apk")){continue;}
            let name=file.file_name().unwrap().to_string_lossy();
            let created=install_game("test",&file,&name,"local","","",&[])?;
            let v=crate::version(text(&created,"id"))?;
            let root=Path::new(text(&v,"path"));
            ensure!(v["has_modloader"]==true && !text(&v,"game_version").is_empty() && name.contains(text(&v,"game_version")),"版本识别失败 {}: {}",name,v["game_version"]);
            assert!(ports.insert(v["port"].as_u64().unwrap()));
            assert!(root.join(HTML).is_file() && !root.join("classes.dex").exists() && !root.join("cordova.js").exists());
            if name.contains("Lyra") {assert!(root.join("img").is_dir());}
            eprintln!("{}: version {} port {}",name,v["game_version"],v["port"]);
        }
        ensure!(ports.len()>=3,"需要三个样本"); Ok(())
    }
}

//! Version-scoped, non-destructive PNG overlays. No arbitrary path or script writes.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
type Layers=BTreeMap<String,String>;
const MAX:usize=700*1024;
const PREFIX:&str="data:image/png;base64,";
static SAVE:Mutex<()>=Mutex::new(());
fn valid(rel:&str)->bool {
    rel.len()<=320 && rel.starts_with("img/") && rel.to_ascii_lowercase().ends_with(".png") && rel.split('/').count()<=15 && rel.split('/').all(|c|{
        let stem=c.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
        !stem.is_empty() && !matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL") && !(stem.len()==4 && (stem.starts_with("COM")||stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit()) && c.len()<=144 && !c.ends_with([' ','.']) && c.chars().all(|x|x.is_alphanumeric()||" _-().（）".contains(x))
    })
}
fn check_png(data:&[u8])->Result<()> {
    ensure!(data.len()<=MAX && data.starts_with(b"\x89PNG\r\n\x1a\n"),"只接受不超过 700 KiB 的 PNG");
    let mut d=png::Decoder::new(Cursor::new(data));d.set_limits(png::Limits{bytes:16<<20});
    let mut reader=d.read_info()?;
    let i=reader.info();ensure!((1..=1024).contains(&i.width)&&(1..=1024).contains(&i.height)&&i.animation_control.is_none(),"仅支持 1–1024 像素的静态 PNG");
    let mut buf=vec![0;reader.output_buffer_size().context("无法读取图像尺寸")?];reader.next_frame(&mut buf)?;reader.finish()?;Ok(())
}
fn folder(v:&V)->Result<PathBuf>{dir(&dir(crate::data(),"studio-v1")?,id(v)?)}
fn index(root:&Path)->Result<Layers>{
    let p=root.join("current.json"); if !p.try_exists()?{return Ok(Layers::new())}
    let m:Layers=serde_json::from_slice(&limited(&p,256<<10)?)?;
    ensure!(m.len()<=256 && m.iter().all(|(k,h)|valid(k)&&h.len()==64&&h.bytes().all(|b|b.is_ascii_hexdigit())),"画板索引异常，已停止写入");Ok(m)
}
fn blob(root:&Path,hash:&str)->Result<Vec<u8>>{
    let data=limited(&root.join(format!("{hash}.png")),MAX)?;ensure!(digest(&data)==hash,"画作校验失败");Ok(data)
}
fn change(root:&Path,rel:&str,data:Option<Vec<u8>>)->Result<()> {
    ensure!(valid(rel),"需要 img/ 下的相对 PNG 路径");
    let _guard=SAVE.lock();let mut m=index(root)?;
    if let Some(data)=data{
        check_png(&data)?;let hash=digest(&data);let p=root.join(format!("{hash}.png"));
        ensure!(m.len()<256 || m.contains_key(rel),"当前版本已有 256 个画层");
        if !p.try_exists()?{create(&p,&data)?;}else{blob(root,&hash)?;}
        m.insert(rel.into(),hash);
        let total=m.values().try_fold(0u64,|n,h|fs::metadata(root.join(format!("{h}.png"))).map(|f|n.saturating_add(f.len())))?;
        ensure!(total<=48<<20,"画包总大小不得超过 48 MiB，请先撤下不使用的画层");
    }else{ensure!(m.remove(rel).is_some(),"这个路径没有生效中的画作");}
    let current=root.join("current.json");
    if current.try_exists()? {create(&root.join(format!("past-{}.json",uid())),&limited(&current,256<<10)?)?;}
    let pending=root.join(uid());create(&pending,&serde_json::to_vec(&m)?)?;fs::rename(pending,current)?;Ok(())
}
fn existing(v:&V)->Option<PathBuf>{
    let base=crate::data().join("studio-v1");let p=base.join(id(v).ok()?);
    (!linked(&base)&&!linked(&p)&&p.is_dir()).then_some(p)
}
pub(super) fn overlay(v:&V,rel:&str)->Option<Vec<u8>>{
    if !valid(rel){return None}let root=existing(v)?;let map=index(&root).ok()?;blob(&root,map.get(rel)?).ok()
}
pub(super) fn active(v:&V)->bool{existing(v).and_then(|root|index(&root).ok()).is_some_and(|m|!m.is_empty())}
// Serve a generated read-only image-only mod last, in addition to the loose-file override.
fn pack(root:&Path)->Result<Vec<u8>>{
    let m=index(root)?;ensure!(!m.is_empty(),"无画作");let mut total=0usize;
    let mut w=zip::ZipWriter::new(Cursor::new(Vec::new()));let opt=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file("boot.json",opt)?;
    let boot=json!({"name":"DoLLauncherStudio","version":"0.2.0","scriptFileList":[],"styleFileList":[],"tweeFileList":[],"imgFileList":m.keys().collect::<Vec<_>>(),"dependenceInfo":[]});
    w.write_all(&serde_json::to_vec(&boot)?)?;
    for (name,h) in m {let data=blob(root,&h)?;total+=data.len();ensure!(total<=48<<20,"画包过大");w.start_file(name,opt)?;w.write_all(&data)?;}
    Ok(w.finish()?.into_inner())
}
pub(super) fn package(v:&V)->Option<Vec<u8>>{pack(&existing(v)?).ok()}
fn png_from_zip<R:Read+Seek>(z:&mut zip::ZipArchive<R>,rel:&str)->Option<Vec<u8>>{
    let f=z.by_name(rel).ok()?;if f.size()>MAX as u64{return None}let mut data=Vec::new();f.take(MAX as u64+1).read_to_end(&mut data).ok()?;check_png(&data).ok()?;Some(data)
}
struct Browse<'a>{want:Option<&'a str>,names:BTreeSet<String>,remaining:usize,truncated:bool,bytes:usize}
impl Browse<'_>{
    fn add(&mut self,k:&str){if valid(k)&&!self.names.contains(k){if self.bytes+k.len()>470000||self.names.len()>=10000{self.truncated=true;return}self.bytes+=k.len();self.names.insert(k.into());}}
    fn zip<R:Read+Seek>(&mut self,reader:R)->Option<Vec<u8>>{
        let mut z=zip::ZipArchive::new(reader).ok()?;
        if let Some(rel)=self.want{return png_from_zip(&mut z,rel)}
        for name in z.file_names(){if self.remaining==0{self.truncated=true;break}self.remaining-=1;self.add(name)}None
    }
    fn walk(&mut self,root:&Path,folder:&Path,depth:usize){
        if linked(folder)||depth>14{return}let Ok(entries)=fs::read_dir(folder)else{return};
        for item in entries.flatten(){if self.remaining==0{self.truncated=true;return}self.remaining-=1;
            let p=item.path();if linked(&p){continue}if p.is_dir(){self.walk(root,&p,depth+1)}else if p.is_file(){if let Ok(rel)=p.strip_prefix(root){self.add(&rel.to_string_lossy().replace('\\',"/"))}}
        }
    }
    fn find(&mut self,v:&V)->Result<Option<Vec<u8>>>{
        let root=Path::new(text(v,"path")?);ensure!(root.is_absolute()&&!linked(root),"游戏目录失效");
        if let Some(rel)=self.want{if let Some(data)=overlay(v,rel){return Ok(Some(data))}}
        else if let Some(store)=existing(v){for k in index(&store)?.keys(){self.add(k)}}
        for (_,path,_) in files(v).into_iter().rev().filter(|p|p.2).take(128){
            if let Ok(f)=File::open(path){if let Some(data)=self.zip(f){return Ok(Some(data))}}
        }
        if let Some(rel)=self.want {if let Ok(p)=safe_path(root,rel){let raw=limited(&p,MAX)?;check_png(&raw)?;return Ok(Some(raw))}}
        else {self.walk(root,&root.join("img"),0)}
        let html=root.join(GAME);
        if html.metadata().is_ok_and(|m|m.len()>96<<20){self.truncated=true;return Ok(None)}
        if let Ok(raw)=limited(&html,96<<20){
            if let Some(start)=regex::bytes::Regex::new(r"window\.modDataValueZipList\s*=\s*\[")?.find(&raw){
                let entries=raw[start.end()..].split(|b|*b==b']').next().unwrap_or_default();
                for b64 in entries.split(|b|*b==b'"'||*b==b'\'').rev().filter(|p|p.starts_with(b"UEs")).take(128){
                    if b64.len()>48<<20{self.truncated=true;continue}
                    if let Ok(data)=STANDARD.decode(b64){if let Some(png)=self.zip(Cursor::new(data)){return Ok(Some(png))}}
                }
            }
        }Ok(None)
    }
}
pub(crate) fn handle(op:&str,b:&V)->Result<V>{
    let v=crate::version(id(b)?)?;
    let rel=if op=="studioList"{""}else{let p=text(b,"path")?;ensure!(valid(p),"仅支持 img/ 下有效的 PNG 路径");p};
    match op{
        "studioList"|"studioRead"=>{
            let mut browse=Browse{want:(op=="studioRead").then_some(rel),names:BTreeSet::new(),remaining:150000,truncated:false,bytes:0};
            let found=browse.find(&v)?;
            if op=="studioList"{return Ok(json!({"files":browse.names,"truncated":browse.truncated}))}
            let bytes=found.context("没有找到可编辑的 PNG，请核对分辨率或所选版本")?;check_png(&bytes)?;
            Ok(json!({"png":format!("{PREFIX}{}",STANDARD.encode(&bytes))}))
        }
        "studioSave"=>{let raw=text(b,"png")?.strip_prefix(PREFIX).context("需要 PNG")?;ensure!(raw.len()<=956000,"画作过大");change(&folder(&v)?,rel,Some(STANDARD.decode(raw)?))?;Ok(json!({"saved":true}))},
        "studioRestore"=>{change(&folder(&v)?,rel,None)?;Ok(json!({"restored":true}))},
        _=>bail!("不支持的画板操作")
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn sample()->Vec<u8>{let mut data=vec![];{let mut encoder=png::Encoder::new(&mut data,2,2);encoder.set_color(png::ColorType::Rgba);let mut w=encoder.write_header().unwrap();w.write_image_data(&[128;16]).unwrap();}data}
    #[test]fn path_and_format(){for k in ["img/../out.png","img/CON.png","x.png","img/.png","img/x.js","img/abc:1.png","img/ab\\c.png","img//c.png"]{assert!(!valid(k),"{k}")};assert!(valid("img/clothes/外套 (1).png"));assert!(check_png(&sample()[..23]).is_err());assert!(check_png(&[1;64]).is_err());}
    #[test]fn image_pack_reversible()->Result<()>{
        let tmp=tempfile::tempdir()?;let root=tmp.path();let key="img/hair/test.png";let data=sample();
        change(root,key,Some(data.clone()))?;let zip=pack(root)?;let b=boot(Cursor::new(&zip))?;assert_eq!(b["imgFileList"],json!([key]));assert_eq!(b["scriptFileList"],json!([]));
        let mut z=zip::ZipArchive::new(Cursor::new(zip))?;assert_eq!(png_from_zip(&mut z,key),Some(data.clone()));
        change(root,key,None)?;assert!(index(root)?.is_empty());assert_eq!(blob(root,&digest(&data))?,data);Ok(())
    }
    pub(in crate::game) fn smoke(a:&V,b:&V)->Result<()>{
        let key="img/clothes/demo.png";let data=sample();let raw=format!("{PREFIX}{}",STANDARD.encode(&data));let args=json!({"id":a["id"],"path":key,"png":raw});
        handle("studioSave",&args)?;assert_eq!(handle("studioRead",&args)?["png"],raw);assert_eq!(handle("studioList",&args)?["files"],json!([key]));assert!(!active(b));
        let url=origin(a)?;let http=reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build()?;
        let get=|k:&str|http.get(format!("{url}{k}")).send();assert_eq!(get(key)?.error_for_status()?.bytes()?.as_ref(),data);
        let list:V=get("modList.json")?.json()?;assert_eq!(list.as_array().unwrap().last().unwrap(),"mods/studio.zip");assert_eq!(boot(Cursor::new(get("mods/studio.zip")?.bytes()?))?["name"],"DoLLauncherStudio");
        handle("studioRestore",&args)?;assert_eq!(get(key)?.status().as_u16(),404);assert!(!active(a));Ok(())
    }
}
#[cfg(test)]pub(crate) fn smoke(a:&V,b:&V)->Result<()>{tests::smoke(a,b)}

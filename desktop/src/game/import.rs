//! Local imports are staged privately. Only the selected module is stored, never extracted into a game.
use super::*;
use std::io::{self, SeekFrom};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const MAX: u64 = 256 << 20;
const MAGIC: &[u8;16] = b"JeremieModLoader";

pub(super) fn is_pack(p:&Path) -> bool {
    p.extension().is_some_and(|e|e.eq_ignore_ascii_case("modpack"))
}

pub(crate) fn boot<R:Read+Seek>(mut reader:R) -> Result<V> {
    let mut magic=[0;16];
    reader.read_exact(&mut magic).context("模组文件不完整")?;
    reader.rewind()?;
    if &magic != MAGIC {return zip_boot(reader)}
    pack_boot(reader)
}

// Read only the public v1 metadata. All module data stays byte-for-byte intact for ModLoader.
fn pack_boot<R:Read+Seek>(mut r:R) -> Result<V> {
    let mut h=[0;128];
    r.read_exact(&mut h)?;
    let offset=|i|u64::from_le_bytes(h[i..i+8].try_into().unwrap());
    let (start,end,data)=(offset(64),offset(72),offset(80));
    let size=r.seek(SeekFrom::End(0))?;
    ensure!(start==128 && end>start+4 && end-start<=4<<20 && data>=end && data%64==0 && data<size && size<=MAX,"MODPACK 目录范围无效");
    r.seek(SeekFrom::Start(start))?;
    let mut meta=vec![0;(end-start) as usize];
    r.read_exact(&mut meta)?;
    let num=|b:&[u8]|u32::from_le_bytes(b[..4].try_into().unwrap()) as u64;
    ensure!(num(&meta)==end-start && meta.last()==Some(&0),"MODPACK 目录不完整");
    let field=|tag:&[u8],n:usize| -> Result<&[u8]> {
        let i=meta.windows(tag.len()).position(|w|w==tag).context("MODPACK 缺少元数据")?+tag.len();
        meta.get(i..i+n).context("MODPACK 元数据被截断")
    };
    ensure!(num(field(b"\x10protocolVersion\0",4)?)==1 && num(field(b"\x10blockSize\0",4)?)==64,"不支持此 MODPACK 协议");
    let range=|tag:&[u8]| -> Result<(u64,u64)> {
        let f=field(tag,26)?;
        ensure!(num(f)==26 && &f[4..7]==b"\x10b\0" && &f[11..14]==b"\x10e\0" && &f[18..21]==b"\x10l\0" && f[25]==0,"MODPACK 区块格式错误");
        let (first,last,len)=(num(&f[7..]),num(&f[14..]),num(&f[21..]));
        ensure!(last>=first && len>0 && (len-1)/64==last-first && data+(last+1)*64<=size,"MODPACK 区块越界或文件不完整");
        Ok((data+first*64,len))
    };
    range(b"\x03fileTreeBlock\0")?;
    let (at,len)=range(b"\x03bootJsonFile\0")?;
    ensure!(len<=4<<20,"模组信息过大");
    r.seek(SeekFrom::Start(at))?;
    let mut bytes=vec![0;len as usize];
    r.read_exact(&mut bytes)?;
    let b=metadata(&bytes).context("无法读取 MODPACK 的公开启动信息")?;
    ensure!(!text(&b,"name")?.trim().is_empty(),"模组名称为空");
    Ok(b)
}

fn hash(path:&Path) -> Result<String> {
    ensure!(!linked(path) && path.is_file() && path.metadata()?.len()<=MAX,"模组文件异常");
    let mut h=Sha256::new();
    io::copy(&mut File::open(path)?.take(MAX+1),&mut h)?;
    Ok(hex::encode(h.finalize()))
}

fn check_file(path:&Path)->Result<File>{
    ensure!(!linked(path) && path.is_file(),"请选择普通文件");
    let file=File::open(path)?;
    ensure!((1..=MAX).contains(&file.metadata()?.len()),"模组文件为空或超过 256 MiB");
    Ok(file)
}

fn normalize(path:&Path,tmp:&Path,nested:bool)->Result<PathBuf>{
    let mut file=check_file(path)?;
    if is_pack(path) {
        let mut magic=[0;16];
        file.read_exact(&mut magic)?;
        ensure!(&magic==MAGIC,"文件不是 Jeremie ModLoader MODPACK，请下载原始主包");
        return Ok(path.into())
    }
    let size=file.metadata()?.len();
    let count=crate::market::entry_count(&mut file,size)?;
    ensure!((1..=100_000).contains(&count),"ZIP 文件数量异常");
    file.rewind()?;
    let mut z=ZipArchive::new(file)?;
    ensure!(z.len() as u64==count,"ZIP 目录重名或不完整");
    let mut entries=vec![];
    let mut seen=HashSet::new();
    let mut remaining=1u64<<30;
    for i in 0..z.len(){
        let m=z.by_index(i)?;
        let name=m.name();
        crate::market::checked_path(name)?;
        ensure!(seen.insert(name.trim_end_matches('/').to_lowercase()),"ZIP 路径重名");
        ensure!(matches!(m.unix_mode().unwrap_or(0)&0o170000,0|0o100000|0o040000),"ZIP 含有链接或特殊文件");
        remaining=remaining.checked_sub(m.size()).context("展开超过 1 GiB")?;
        if m.is_dir(){ensure!(m.size()==0,"异常目录");continue}
        if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store"){continue}
        entries.push((i,name.to_string()));
    }
    let roots:Vec<_>=entries.iter().filter_map(|(_,name)|name.strip_suffix("boot.json").filter(|s|s.is_empty()||s.ends_with('/'))).collect();
    ensure!(roots.len()<=1,"找到多个 boot.json，请分开导入每个模组");
    if roots.is_empty(){
        let inner:Vec<_>=entries.iter().filter(|(_,n)|is_pack(Path::new(n))||n.to_ascii_lowercase().ends_with(".zip")).collect();
        ensure!(inner.len()<=1,"压缩包里有多个模组，请解压后逐个导入");
        if let Some((i,n))=inner.first(){
            ensure!(!nested,"压缩包嵌套过深，请解压后选择单个模组");
            let target=tmp.join(if is_pack(Path::new(n)){"inner.modpack"}else{"inner.zip"});
            let m=z.by_index(*i)?;
            let len=m.size();
            ensure!(len<=MAX,"内层模组超过 256 MiB");
            ensure!(io::copy(&mut m.take(len+1),&mut File::create_new(&target)?)?==len,"内层模组不完整");
            return normalize(&target,tmp,true);
        }
    }
    let images=roots.is_empty();
    let prefix=if let Some(root)=roots.first(){*root}else{
        entries.iter().find_map(|(_,n)|n.find("img/").filter(|&i|i==0||n.as_bytes()[i-1]==b'/').map(|i|&n[..i]))
            .context("缺少 boot.json 或 img/ 图片目录，请选择发布包，不要选择源码 ZIP")?
    };
    let dest=tmp.join("normalized.zip");
    let mut out=if prefix.is_empty()&&!images {None}else{Some(ZipWriter::new(File::create_new(&dest)?))};
    let mut pngs=vec![];
    for (i,n) in &entries {
        let Some(rel)=n.strip_prefix(prefix).filter(|rel|!images||rel.starts_with("img/")) else {
            ensure!(matches!(Path::new(n).extension().and_then(|s|s.to_str()).map(str::to_ascii_lowercase).as_deref(),Some("txt"|"md")),"多个目录或包含其他内容，请单独打包一个模组或 img/ 目录");
            continue;
        };
        let mut m=z.by_index(*i)?;
        let size=m.size();
        if images {
            ensure!(rel.to_ascii_lowercase().ends_with(".png") && size>=24,"纯图片包只支持 img/ 下的 PNG");
            ensure!(size<=16<<20,"纯图片包中单张 PNG 不能超过 16 MiB");
             let mut raw=Vec::new();
             (&mut m).take(size+1).read_to_end(&mut raw)?;
             ensure!(raw.len() as u64==size,"图片文件长度异常");
             let mut decoder=png::Decoder::new(Cursor::new(raw));
             decoder.set_limits(png::Limits{bytes:16<<20});
             let mut image=decoder.read_info().context("无法读取美化包中的 PNG")?;
             let info=image.info();
             ensure!((1..=8192).contains(&info.width) && (1..=8192).contains(&info.height),"图片尺寸异常");
             image.finish().context("PNG 文件不完整")?;
             drop(image);
             pngs.push(rel);
             drop(m);
             m=z.by_index(*i)?;
         }
        let mut reader=m.take(size+1);
        let copied=if let Some(writer)=out.as_mut(){
            writer.start_file(rel,SimpleFileOptions::default().last_modified_time(zip::DateTime::default()))?;
            io::copy(&mut reader,writer)?
        }else{io::copy(&mut reader,&mut io::sink())?};
        ensure!(copied==size,"ZIP 文件长度异常");
    }
    let Some(mut writer)=out else{return Ok(path.into())};
    if images {
        ensure!(!pngs.is_empty(),"没有找到 img/ 下的 PNG");
        let manifest=json!({"name":format!("Beauty-{}",&hash(path)?[..12]),"version":"1.0.0",
            "imgFileList":pngs,"scriptFileList":[],"styleFileList":[],"tweeFileList":[],"dependenceInfo":[]});
        writer.start_file("boot.json",SimpleFileOptions::default().last_modified_time(zip::DateTime::default()))?;
        writer.write_all(&serde_json::to_vec(&manifest)?)?;
    }
    writer.finish()?;
    Ok(dest)
}

pub(super) fn install(v:&V,path:&Path)->Result<String>{
    let pack=is_pack(path);
    ensure!(pack||path.extension().is_some_and(|e|e.eq_ignore_ascii_case("zip")),"请选择 ZIP 或 MODPACK");
    let folder=dir(&library(v)?,"packages")?;
    let tmp=tempfile::tempdir_in(&folder)?;
    let staged=tmp.path().join(if pack{"source.modpack"}else{"source.zip"});
    let mut input=check_file(path)?.take(MAX+1);
    let mut output=File::create_new(&staged)?;
    ensure!(io::copy(&mut input,&mut output)?<=MAX,"模组文件过大");
    drop(output);
    let prepared=normalize(&staged,tmp.path(),false)?;
    let b=boot(check_file(&prepared)?)?;
    ensure!(!text(&b,"name")?.trim().is_empty(),"模组名称为空");
    let digest_hex=hash(&prepared)?;
    let ext=if is_pack(&prepared){"modpack"}else{"zip"};
    let mut stem=path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    while stem.len()>148 || stem.chars().count()>84 {stem.pop();}
    let _g=MODS.lock();
    let mut s=state(v)?;
    let prefix=format!("{}-",&digest_hex[..16]);
    let mut dest=folder.join(format!("{prefix}{stem}.{ext}"));
    for entry in fs::read_dir(&folder)? {
        let entry=entry?;
        if entry.file_name().to_string_lossy().starts_with(&prefix) && entry.path().extension()==dest.extension() && hash(&entry.path())?==digest_hex {
            dest=entry.path();break;
        }
    }
    if !dest.try_exists()? {fs::rename(&prepared,&dest)?;}
    ensure!(hash(&dest)?==digest_hex,"同名文件内容不一致");
    let mid=digest(dest.to_string_lossy().to_lowercase().as_bytes())[..24].to_string();
    s["hidden"]=json!(keys(&s,"hidden").into_iter().filter(|x|x!=&mid).collect::<Vec<_>>());
    commit(v,&s)?;
    Ok(mid)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(entries:&[(&str,&[u8])])->Result<Vec<u8>>{
        let mut z=ZipWriter::new(Cursor::new(Vec::new()));
        for (name,body) in entries {
            z.start_file(*name,SimpleFileOptions::default())?;
            z.write_all(body)?;
        }
        Ok(z.finish()?.into_inner())
    }

    #[test]
    fn wrapped_beauty_and_invalid_paths()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let path=tmp.path().join("beauty.zip");
        let root=br#"{"name":"wrapped"}"#;
        let wrapped=archive(&[("download/pack/boot.json",root),("download/pack/images/a",b"ok")])?;
        fs::write(&path,archive(&[("v1/pack.mod.zip",&wrapped),("README.txt",b"notes")])?)?;
        let out=normalize(&path,tmp.path(),false)?;
        assert_eq!(boot(File::open(out)?)?["name"],"wrapped");
        for files in [vec![("../boot.json",root.as_slice())],vec![("one/boot.json",root),("two/boot.json",root)],
            vec![("a.zip",root),("b.zip",root)],vec![("img/x.png",root)],vec![("a/boot.json",root),("side.js",root)]] {
            fs::write(&path,archive(&files)?)?;
            let work=tempfile::tempdir()?;
            assert!(normalize(&path,work.path(),false).is_err());
        }
        assert!(boot(Cursor::new([MAGIC.as_slice(),&[0u8;112]].concat())).is_err());
        Ok(())
    }

    #[test]
    fn images_only_make_a_passive_mod()->Result<()> {
        let tmp=tempfile::tempdir()?;
        let path=tmp.path().join("images.zip");
        let mut png=Vec::new();
        {
            let enc=png::Encoder::new(&mut png,1,1);
            let mut w=enc.write_header()?;
            w.write_image_data(&[255])?;
        }
        fs::write(&path,archive(&[("美化/img/hair/a.png",&png),("README.md",b"notes")])?)?;
        let out=normalize(&path,tmp.path(),false)?;
        let b=boot(File::open(&out)?)?;
        assert_eq!(b["imgFileList"],json!(["img/hair/a.png"]));
        assert_eq!(b["scriptFileList"],json!([]));
        assert_eq!(ZipArchive::new(File::open(out)?)?.len(),2);
        Ok(())
    }

    #[test]
    #[ignore="requires original publisher main packages, no module execution"]
    fn original_modpack_roundtrip()->Result<()> {
        let tmp=tempfile::tempdir()?;
        crate::init(tmp.path().join("library"))?;
        let root=tmp.path().join("fixture");
        fs::create_dir(&root)?;
        fs::write(root.join(GAME),"StartConfig.version = '0.5.12.13'; window.modDataValueZipList=[]")?;
        let v=crate::register(&root,"Fixture","external","","")?;
        let assets:V=serde_json::from_str(include_str!("../../resources/wiki-downloads.json"))?;
        let mut tested=0;
        for a in assets.as_array().unwrap().iter().filter(|a|a["index"]==74){
            let p=PathBuf::from(std::env::var("DOL_PACK_TEST")?).join(text(a,"file")?);
            assert_eq!(hash(&p)?,a["sha256"]);
            let mid=install(&v,&p)?;
            assert_eq!(mid,install(&v,&p)?);
            let b=boot(File::open(&p)?)?;
            assert_eq!(b["name"],a["boot"]);
            assert_eq!(format!("v{}",text(&b,"version")?),a["tag"]);
            let mut bad=fs::read(&p)?;
            bad.truncate(bad.len()/2);
            assert!(boot(Cursor::new(bad)).is_err());
            change(&v,&json!({"action":"enable","mid":mid}))?;
            let url=origin(&v)?;
            let list:V=reqwest::blocking::get(format!("{url}modList.json"))?.json()?;
            assert_eq!(list,json!([format!("mods/{mid}.modpack")]));
            let bytes=reqwest::blocking::get(format!("{url}{}",list[0].as_str().unwrap()))?.bytes()?;
            assert_eq!(digest(&bytes),a["sha256"]);
            change(&v,&json!({"action":"disable","mid":mid}))?;
            tested+=1;
        }
        assert_eq!(tested,2);
        Ok(())
    }
}

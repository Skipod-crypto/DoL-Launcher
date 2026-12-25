//! Android calls into the same dispatcher as the desktop frontend. JNI handles
//! are borrowed only for the duration of a request, never saved in a worker.
use super::*;
use jni::{objects::{JObject, JString, JValue}, sys::jstring, JNIEnv};
use std::{cell::RefCell, panic::{catch_unwind, AssertUnwindSafe}};

pub struct AppHandle<'a,'local> {
    env: RefCell<&'a mut JNIEnv<'local>>,
    activity: JObject<'local>,
}
impl AppHandle<'_, '_> {
    pub fn show_snapshot(&self, url: &str) -> Result<()> {
        let mut env = self.env.borrow_mut();
        let url = env.new_string(url)?;
        env.call_method(&self.activity, "showSnapshot", "(Ljava/lang/String;)V", &[JValue::Object(&url)])?;
        Ok(())
    }
    pub fn close_snapshot(&self) -> Result<()> {
        self.env.borrow_mut().call_method(&self.activity, "closeSnapshot", "()V", &[])?;
        Ok(())
    }
}

// Only a copy created from the Android system document picker may be imported.
pub fn import_path(path: &Path, ext: &str) -> Result<PathBuf> {
    let p = path.canonicalize().context("请重新选择文件")?;
    ensure!(p == path && p.is_file() && p.parent().and_then(Path::parent) == Some(data().join("imports").as_path())
        && p.extension().is_some_and(|e|if ext=="mod"{e.eq_ignore_ascii_case("zip")||e.eq_ignore_ascii_case("modpack")}else{e.eq_ignore_ascii_case(ext)}), "请用系统文件选择器导入 .{ext} 文件");
    Ok(p)
}

fn reply(env: &JNIEnv, value: String) -> jstring {
    env.new_string(value).map(JString::into_raw).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_local_dol_launcher_MainActivity_initCore(
    mut env: JNIEnv, _: JObject, root: JString,
) -> jstring {
    static INIT: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
        let _guard = INIT.lock();
        let dir: String = env.get_string(&root)?.into();
        let dir = Path::new(&dir).canonicalize()?;
        ensure!(dir.is_absolute() && dir.is_dir(),"应用目录不可用");
        if let Some(old) = DATA.get() {
            ensure!(*old == dir,"应用目录已变化");
            library(&db()?)?;
            Ok(())
        } else { init(dir) }
    })).unwrap_or_else(|_|Err(anyhow!("初始化失败")));
    reply(&env,result.err().map(|e| format!("{e:#}")).unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_local_dol_launcher_MainActivity_requestCore<'local>(
    mut env: JNIEnv<'local>, activity: JObject<'local>, op: JString<'local>, body: JString<'local>,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<Value> {
        ensure!(DATA.get().is_some(),"应用未初始化");
        let op: String = env.get_string(&op)?.into();
        let body: String = env.get_string(&body)?.into();
        let body: Value = serde_json::from_str(&body)?;
        ensure!(body.is_object(), "请求参数必须为对象");
        let app = AppHandle { env: RefCell::new(&mut env), activity };
        dispatch(&app,&op,&body)
    })).unwrap_or_else(|_|Err(anyhow!("操作异常，请核对结果后再试")));
    let envelope = match result {
        Ok(value) => json!({"ok":true,"data":value}),
        Err(err) => json!({"ok":false,"error":format!("{err:#}")}),
    };
    reply(&env, envelope.to_string())
}

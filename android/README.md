# DoL Launcher · Android ARM64 测试版

仅适用于支持 arm64-v8a 的 Android 7.0（API 24）及以上设备。请使用较新的 Android System WebView。安装包只包含启动器，不含游戏、模组或个人存档。此分支不替换 Windows 正式版。

## 使用

1. 在「添加游戏」获取在线版本，或选择本地 APK / ZIP。在线列表优先展示带 SHA-256 的上游 APK；没有适用 APK 时可用 ZIP。两种操作的存档互不相通：
   - **导入启动器**：提取 APK 里的 `assets/www/index.html` 与网页资源，不执行 APK 的原生代码。在线汉化组版本另行校验并配套导入同版汉化、原图。导入本地 APK 不自动补齐发行附件。也支持根目录或一层子目录中有唯一 `Degrees of Lewdity.html` 的游戏 ZIP。
   - **独立安装**：下载原始 APK，交给系统安装器确认。仅支持已核验的汉化组和 Lyra 在线 APK，不附加外部汉化、原图或模组。系统可能提示允许此来源安装应用，可取消，导入模式不需要这项授权。安装同包名的版本可能会更新已有游戏，请先备份；独立应用的存档、模组不由启动器管理。
2. 回到游戏库，选择版本后启动。模组与美化按版本管理。联网获取 GitHub 资源需要手机网络能够访问相应站点，不读取电脑上的代理配置。
3. 每个版本保留独立的本机端口。若端口被占用，启动器会报错而不会静默更换存档位置。切换版本或备份前请在游戏中保存，再退出游戏。不要同时运行同一版本。
4. 槽位快照用于应用内备份及恢复，恢复会先备份当前槽位。外部 `.save` 文件归档与游戏内读档是两种不同操作。移除版本仅取消登记，不释放其占用空间。

**卸载或清除应用数据会丢失游戏库、槽位和应用内备份。** 请先用游戏自身的导出功能在应用外留存重要存档，并确认可以读回。测试时请只用可丢弃的副本。不要把仅通过构建、签名或静态检查视为真机兼容性保证。

## 构建（Windows，PowerShell 7.4+）

桌面版保留 Tauri；安卓版以 Java Activity 承载本地 Vue 页面，通过 JNI 调用同一套 Rust 模组、安装、资源和存档逻辑。管理页和游戏页使用不同的 WebView，游戏页没有启动器管理桥。无需 Android Studio、Gradle 或 Tauri CLI。

准备 JDK 21、Node 24、Rust stable（含 `aarch64-linux-android`）、Android SDK Platform 36、Build-Tools 36.0.0 和 NDK r29。`JAVA_HOME`、`ANDROID_HOME`、`CARGO_TARGET_DIR`（仓库外的绝对路径）和 `NDK_HOME` 必须指向自己的对应目录。由仓库根目录执行：

```powershell
$bin = Join-Path $env:NDK_HOME 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin/aarch64-linux-android24-clang.cmd"
$env:CC_aarch64_linux_android = $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
$env:CXX_aarch64_linux_android = "$bin/aarch64-linux-android24-clang++.cmd"
$env:AR_aarch64_linux_android = "$bin/llvm-ar.exe"
$env:Path = "$bin;$env:Path"
npm.cmd --prefix desktop/ui ci --ignore-scripts
cargo fetch --locked --manifest-path android/Cargo.toml --target aarch64-linux-android
& ./android/build.ps1
```

脚本调用 AAPT2、javac、D8、zipalign 和 apksigner。默认在 `CARGO_TARGET_DIR` 的同级 `apks` 下生成带唯一编号的 APK，密钥保存在同级 `keys/local.dol.launcher`，可用 `-KeyDir` 和 `-OutputDir` 指定仓库外目录。签名为个人测试用途；同一设备覆盖更新需要同一签名。请安全保管密钥和 Windows 用户绑定的 DPAPI 数据，切勿提交到仓库。不同签名不能直接覆盖，请勿为了测试而卸载已有数据的应用。

## 真机验收清单

- 冷启动，测试竖屏、横屏、返回键及切到后台再恢复。
- 分别导入本地 APK、在线 APK 和 ZIP；检查中文资源、图片、模组启停和排序。
- 在无同名游戏的测试设备验证系统安装器取消、授权后重试及独立启动，不用真实存档测试覆盖更新。
- 用两个版本的不同测试存档验证冷启动读回、槽位隔离、备份和恢复前自动快照。
- 检查文档选择器的取消、导入、导出与外部文件读回。检查断网、存储不足和端口占用时的提示。

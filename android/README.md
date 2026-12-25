# DoL Launcher 0.2.3-Xmas · Android ARM64

仅支持 Android 7.0 以上 ARM64 设备。见[安装与备份](../README.md)。构建时通过 `DOL_POLICY_PUBLIC_HEX` 配置与策略服务匹配的 Ed25519 验签公钥；未配置时仅开放本地功能。发行版使用 `desktop/resources` 中的索引和发行信息快照，非游戏文件。生产 APK 使用原证书签名，开发者自签版本不能覆盖已发布的 APK。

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
- 分别导入本地 APK 和 ZIP；检查中文资源、图片、模组启停和排序。
- 用测试存档检查覆盖更新、冲突提示和像素画板，核对撤下画作后原图恢复。
- 用两个版本的不同测试存档验证冷启动读回、槽位隔离、备份和恢复前自动快照。
- 检查文档选择器的取消、导入、导出与外部文件读回。检查断网、存储不足和端口占用时的提示。

# DoL Launcher · v0.2.1-fix 开发说明

安装、更新和故障排除请看[项目首页](../README.md)。本目录是 Rust / Tauri 2 / Vue 3 的桌面版工程。版本号为 `0.2.1-fix`，发行标签为 `v0.2.1-fix`。

## 构建

Windows x64，Visual Studio C++ Build Tools、Windows SDK、WebView2 Runtime、Node.js。工具链使用此目录下的 `.tools/cargo` 和 `.tools/rustup`，按项目配置，不要求修改系统 PATH。构建时通过 `DOL_POLICY_PUBLIC_HEX` 配置与策略服务匹配的 Ed25519 验签公钥；未配置时仅开放本地功能。发行版使用 `desktop/resources` 中的索引和发行信息快照，非游戏文件。

常规开发环境中使用稳定版 Rust MSVC 与 Node.js 22.12+，在 `desktop` 目录执行：

```powershell
npm.cmd --prefix ui ci --ignore-scripts
npm.cmd --prefix ui run build
cargo test --release --locked
cargo build --release --locked
```

常规输出在 `target/release/dol-launcher.exe`。项目私有工具链就绪时，也可以运行 `pwsh -NoProfile -File .\build.ps1`。脚本使用 `.tools` 下的本地工具链和缓存，不负责安装 Rust。每次发版应同步 Cargo、Tauri、前端包及其锁文件、界面版本和打包脚本，检查生成的 EXE 文件版本。

脚本依次构建界面、运行 Rust 测试并编译桌面程序；任一步失败时不会复制发行 EXE。启动器使用系统 WebView2，无需 Python。首次启动前应将 EXE 放到独立、可写的位置。

## 数据边界

新版使用 EXE 同目录的 `data-alpha`，不会自动迁移旧版 `data`。SQLite 记录版本目录、编号和端口；移出游戏不代表删除原件。游戏和管理界面使用独立的 WebView 数据目录。每个游戏使用独立端口，端口被占用时拒绝自动切换。注册旧游戏只引用现有目录，不会搬迁浏览器存档；迁移前先在旧游戏中导出 `.save`，再通过目标游戏本身导入。不要把旧版浏览器资料直接复制到 WebView2 目录。

模组可执行脚本。仅使用有权使用的可信本地素材。画板覆盖文件按版本存放在 `data-alpha/studio-v1` 中，备份时请一并保留。

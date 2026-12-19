# DoL Launcher · v0.1.0 开发说明

安装、更新和故障排除请看[项目首页](../README.md)。本目录是 Rust / Tauri 2 / Vue 3 的桌面版工程。版本号为 `0.1.0`，发行标签为 `v0.1.0`。

## 构建

Windows x64，Visual Studio C++ Build Tools、Windows SDK、WebView2 Runtime、Node.js。工具链使用此目录下的 `.tools/cargo` 和 `.tools/rustup`，按项目配置，不要求修改系统 PATH。保留同级上方 `app` 内的三份资源索引，Rust 编译时会将索引嵌入程序。索引来源：[中文维基公开模组，修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，中文维基贡献者，整理的 Wiki 索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与第三方模组不随程序分发。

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

下载的模组含可执行脚本。普通模组默认不自动启用；中文套装会启用已校验的汉化和原图。校验摘要不能证明代码安全。公开列表的作者跳转并非已验证附件。首次测试建议用游戏副本和临时存档。

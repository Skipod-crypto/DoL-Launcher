# DoL Launcher · v0.1.0alpha

独立开发分支，用户界面显示 `v0.1.0alpha`。Cargo、Tauri 和 npm 使用符合 SemVer 的 `0.1.0-alpha`。这不是旧版启动器的覆盖更新。

## 构建

Windows x64，Visual Studio C++ Build Tools、Windows SDK、WebView2 Runtime、Node.js。工具链使用此目录下的 `.tools/cargo` 和 `.tools/rustup`，按项目配置，不要求修改系统 PATH。保留同级上方 `app` 内的三份资源索引，Rust 编译时会将索引嵌入程序。索引来源：[中文维基公开模组，修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，中文维基贡献者，整理的 Wiki 索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与第三方模组不随程序分发。

```powershell
pwsh -NoProfile -File .\build.ps1
```

脚本依次构建界面、运行 Rust 测试并编译桌面程序；任一步失败时不会复制发行 EXE。启动器使用系统 WebView2，无需 Python。首次启动前应将 EXE 放到独立、可写的位置。

## 数据边界

新版使用 EXE 同目录的 `data-alpha`，不会自动迁移旧版 `data`。SQLite 记录版本目录、编号和端口；移出游戏不代表删除原件。游戏和管理界面使用独立的 WebView 数据目录。每个游戏使用独立端口，端口被占用时拒绝自动切换。注册旧游戏只引用现有目录，不会搬迁浏览器存档；迁移前先在旧游戏中导出 `.save`，再通过目标游戏本身导入。不要把旧版浏览器资料直接复制到 WebView2 目录。

下载的模组含可执行脚本。默认不自动启用，校验摘要不能证明代码安全。公开列表的作者跳转并非已验证附件。首次测试建议用游戏副本和临时存档。

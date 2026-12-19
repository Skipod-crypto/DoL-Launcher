[![DoL Launcher · 旧档照玩，新版另开。· MIT](docs/screenshots/banner.png)](https://dol-launcher.pages.dev/)

<p align="center">
  <strong><a href="https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.1.0/DoL-Launcher-v0.1.0.exe">下载 Windows 正式版 · EXE</a></strong>　｜　<strong><a href="https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.1.0-android-alpha.2/DoL-Launcher-v0.1.0-android-alpha.2-arm64-v8a.apk">下载 Android 测试版 · APK</a></strong>
</p>
<p align="center">
  GitHub 下载慢？ <strong><a href="https://skipod.lanzoul.com/b00rpian4j">国内备用下载 · 蓝奏云</a></strong>　提取码：<code>0000</code>　·　<a href="https://dol-launcher.pages.dev/#verify">核对安装包</a>
</p>
<p align="center">
  <a href="https://dol-launcher.pages.dev/">项目官网</a> · <a href="https://github.com/Skipod-crypto/DoL-Launcher/releases">全部版本</a> · <a href="https://github.com/Skipod-crypto/DoL-Launcher/issues/new/choose">反馈与建议</a> · <a href="CONTRIBUTING.md">参与贡献</a> · <a href="LICENSE">MIT 许可证</a>
</p>

**DoL Launcher** 是面向 Windows 和 Android 的非官方 Degrees of Lewdity 启动器。把「主存档」和「试模组」分别加入游戏库，就能为每个版本单独管理模组、美化、加载顺序和存档。

> 只需下载对应平台的一个文件。启动器不含游戏本体、第三方模组或存档。仅供成年玩家使用，请遵守原作者授权和所在平台规则。

| 平台 | 当前版本 | 运行要求 |
| --- | --- | --- |
| Windows x64 | [v0.1.0 正式版](https://github.com/Skipod-crypto/DoL-Launcher/releases/tag/v0.1.0) · 14.05 MiB | 需 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) |
| Android ARM64 | [v0.1.0 Alpha 2](https://github.com/Skipod-crypto/DoL-Launcher/releases/tag/v0.1.0-android-alpha.2) · 8.08 MiB | Android 7.0 及以上，建议更新 Android System WebView |

[首次使用](#第一次使用) · [安卓安装方式](#安卓的两个按钮有什么区别) · [模组与美化](#模组美化与排序) · [存档迁移](#备份与迁移存档) · [更新与备份](#更新启动器不丢旧数据) · [常见问题](#常见问题)

<details>
<summary>查看启动器首页截图（Windows 版）</summary>

![Windows 版首页：选择当前版本、启动游戏和查看模组状态](docs/screenshots/01-home.png)

</details>

## 第一次使用

### 先装启动器

- **Windows**：把下载的 EXE 放进一个独立、可写的文件夹，例如 `D:\Games\DoL-Launcher`，双击运行。首次启动会在旁边创建 `data-alpha`。不需要安装 Python、Node.js 或 Rust。
- **Android**：安装上方的启动器 APK。首次打开空游戏库会进入「添加游戏」。以后可从底部「更多」进入添加游戏、模组市场、美化中心和下载管理。

GitHub 的 `Source code` 是源码，不是安装包。使用蓝奏云时，Windows 选 EXE，安卓选 APK，以网盘实际文件为准。安装前可对照[官网校验值](https://dol-launcher.pages.dev/#verify)或对应发行页的 SHA-256，不一致请勿安装。网盘只提供启动器备用下载，不改变游戏和模组的下载来源。

### 想玩中文版，怎么选？

1. 打开 **添加游戏 → 在线下载**，选择 **汉化组构建 → 获取版本**。第一次使用可先选标准版。
2. Windows 点 **下载安装**，Android 点 **导入启动器**。启动器会配套获取同一发行版的游戏本体、中文汉化和原版图片，并启用后两项。
3. 在 **下载管理** 查看进度。完成后回到 **游戏库**，找到刚添加的版本，点 **启动**。先确认菜单、文字和图片正常，再装其他模组。

想直接用搭配好的美化，可以改选 **Lyra 整合包**。想自己搭配语言和图片，可以选 **英文原版 + ModLoader**。这三个入口添加的都是游戏版本，不是单独的模组。

### 安卓的两个按钮有什么区别？

安卓在线列表优先显示可用的游戏 APK，同名 ZIP 收在「ZIP 备用下载」里。没有可用 APK 时，仍可导入 ZIP。

| 你的目的 | 选择 | 结果 |
| --- | --- | --- |
| 想切换版本、装模组、管理存档 | **导入启动器** | 提取游戏网页资源，在启动器内运行，不另装应用。在线导入汉化组版会配齐汉化和原图。 |
| 想在手机桌面单独打开游戏 | **独立安装** | 只下载上游原始 APK。完成后到「下载管理」点「打开安装器」，由安卓系统确认安装。不会附加另行发布的汉化、图片或模组。 |

**两种方式不共享存档。** 独立安装的游戏不归启动器管理，同包名的 APK 可能会更新已有游戏。请先导出重要存档。只有让启动器发起独立安装时，系统才可能要求为它开启「安装未知应用」权限；只用导入模式不需要授予这项权限。

### 已经有游戏文件？

| 手头的文件 | 添加方式 |
| --- | --- |
| Windows 上已解压的游戏目录 | 「添加游戏 → 本机扫描 → 浏览」，选择包含 `Degrees of Lewdity.html` 的文件夹，扫描后点「添加」。只登记路径，不移动原文件。 |
| 完整游戏 ZIP | Windows 选「添加游戏 → 本地 ZIP」，安卓选「添加游戏 → 本地导入」。入口 `Degrees of Lewdity.html` 应在根目录或一层子目录内。 |
| 安卓游戏 APK | 「添加游戏 → 本地导入 → 选择 APK / ZIP → 导入启动器」。仅支持包含可识别 DoL 网页资源的 APK，不会自动补齐单独发布的附件。 |
| 模组或美化 ZIP | 先选定游戏版本，再到「模组管理 → 从本地导入 ZIP」。不要解压，也不要当成游戏安装。 |

## 模组、美化与排序

**先看右上角选中的是哪个版本。** 模组、启用状态和加载顺序都跟着当前版本走。可以在游戏库用铅笔按钮给同名版本改个容易区分的名字。

1. 在 **模组市场** 搜索名称、作者或文件名。「可直装」可以直接下载；「仅跳转」会打开作者页面。内置 Wiki 索引是快照，「刷新基础源」不会实时同步整个 Wiki。
2. 下载后到 **模组管理** 打开开关。普通模组默认不启用，也不会自动装齐所有前置。本地模组 ZIP 的根目录应有 `boot.json`。模组可执行脚本，只使用可信来源。
3. 清空搜索并把筛选设为「全部」，用上下箭头调整顺序；Windows 也可以拖动左侧手柄。一般先放前置，再放依赖它的模组，最后放扩展和补丁。**关闭游戏后重新启动**，修改才会生效。
4. 在 **美化中心** 筛选图片和外观资源，下载后同样到「模组管理」启用。想换一套美化，先停用原来同类的包，再启用新包。

启动器会检查依赖名称、别名和常见数字版本范围，但不能保证任意组合都兼容。游戏内嵌包只读；游戏内另行加载的同名包可能覆盖外部包。「移除」会隐藏并停用外部包，不删除原件。

<details>
<summary>展开查看模组市场、模组管理和美化中心截图（Windows 版）</summary>

![模组市场：按名称、分类与下载方式筛选](docs/screenshots/02-market.png)

![模组管理：开关、排序与内嵌包](docs/screenshots/04-mods.png)

![美化中心：筛选外观资源](docs/screenshots/03-beauty.png)

</details>

## 备份与迁移存档

每个登记版本使用独立的本地端口。直接打开 HTML、用普通浏览器玩、从启动器启动或打开独立安装的游戏，看到的存档可能不同。找不到存档时，先确认原来是从哪个入口、哪个版本进去的。

- **电脑和手机之间换设备**：在原游戏内导出 `.save`，把文件传到另一台设备，在目标游戏内导入并读档确认。启动器里的「归档 .save 文件」只保存文件副本，不会写入游戏槽位。
- **同一个启动器内迁移整组槽位**：先关闭游戏，选中源版本，在「存档管理」点「备份当前版本」。再切到目标版本，找到刚才的快照，点「恢复至当前版本」。**会替换目标版本的全部槽位，不会合并。** 恢复前会先创建目标快照；若超时，先进入游戏核对，不要连续覆盖。
- **快照范围**：只包含 IndexedDB 中的 `saves` 和 `details`，不包含全部设置、旁加载模组或浏览器资料。跨版本、跨模组组合不保证兼容，重要存档请额外导出到应用外。

## 更新启动器，不丢旧数据

**Windows**：先导出重要存档，关闭游戏和启动器，备份整个 `data-alpha`。把新版 EXE 放在旧 EXE 旁边，不要同时运行两个版本。正式版仍沿用这个目录名，不要改名、删除或合并。扫描登记的外部游戏文件夹也要保留在原位置。

**Android**：Alpha 2 与 Alpha 1 的启动器包名、签名相同，可直接更新，**不要先卸载**。卸载或清除应用数据会删除启动器内的游戏、模组、槽位和应用内备份。更新前请先把重要存档导出到应用外，并确认能读回。

## 常见问题

| 遇到的问题 | 怎么处理 |
| --- | --- |
| 下载后还是英文，或没有图片 | 先确认当前版本。在线添加的汉化组版若提示缺组件，关闭游戏后点「补齐中文组件」。本地导入、扫描登记的版本需手动补齐；安卓独立安装不会自动加装外部组件。 |
| 安卓点了「独立安装」，游戏库里却没有 | 这是独立应用。到「下载管理」点「打开安装器」，安装完成后从手机桌面打开。想在游戏库管理，请改选「导入启动器」。 |
| 模组已下载却看不到或没生效 | 核对下载任务的目标版本，清空筛选，确认开关、前置和顺序，再重启游戏。游戏本身需要支持 ModLoader 远程清单加载。 |
| Windows 扫描不到，或双击没窗口 | 扫描只列出未登记版本，请直接选择游戏入口所在文件夹。启动器打不开时，检查目录是否可写、WebView2 是否可用。 |
| 本地游戏打不开，提示端口占用 | 关闭重复运行的实例，确保 `127.0.0.1` 和 `localhost` 直连。不要随意改端口、删除数据库或清空应用数据。 |
| 能查版本，下载却停在 0 B 或超时 | 目录和附件使用不同域名。检查当前设备能否访问 `api.github.com`、`github.com` 和 `release-assets.githubusercontent.com`，再到「下载管理」重试。若结果不确定，先查游戏库，避免重复安装。 |

**Windows 网络设置**：下载器读取当前用户的系统代理，不要求固定端口。仅开浏览器插件不一定有效。遇到错误 10054，可检查系统代理端口、`HTTPS_PROXY`、`ALL_PROXY` 和 `NO_PROXY`。只配置 PAC 时，不要假定下载器能执行它。**Android 使用手机自己的网络**，不会沿用电脑的代理设置。不要为下载关闭证书校验。

仍有问题？先[搜索已有反馈](https://github.com/Skipod-crypto/DoL-Launcher/issues)，也可以[报告故障](https://github.com/Skipod-crypto/DoL-Launcher/issues/new?template=bug.yml)或[提出功能建议](https://github.com/Skipod-crypto/DoL-Launcher/issues/new?template=feature.yml)。请遮住个人路径、账号和存档内容。

## 来源与开发

DoL Launcher 的原创代码及配套文档采用 [MIT 许可证](LICENSE)。使用、修改或分发时，请在软件副本或实质性部分中保留版权和许可声明。第三方依赖、游戏、模组及 Wiki 内容不因本项目采用 MIT 而改变原有许可。

游戏发行源：[汉化组](https://github.com/Eltirosto/Degrees-of-Lewdity-Chinese-Localization/releases) · [Lyra](https://github.com/DoL-Lyra/Lyra/releases) · [英文 ModLoader](https://github.com/Lyoko-Jeremie/DoLModLoaderBuild/releases)。模组资料：[中文 Wiki 模组列表](https://degreesoflewditycn.miraheze.org/wiki/模组列表)。感谢游戏作者、汉化组、模组作者和 Wiki 贡献者。

索引取自 [Degrees of Lewdity CN《模组列表》修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，整理后的名称、作者和跳转索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与模组遵循各自的许可。文中截图来自 Windows v0.1.0 前端的隔离演示，路径和版本显示名称已脱敏。

[Windows 开发说明](desktop/README.md) · [Android 源码及构建说明](https://github.com/Skipod-crypto/DoL-Launcher/tree/feature/android-arm64/android) · [历史 Python 版](docs/legacy-python.md)。仓库根目录的 `start.bat` 是历史版本入口，使用上方两个版本都不需要它。

[![DoL Launcher · 旧档照玩，新版另开。· MIT](docs/screenshots/banner.png)](https://dol-launcher.pages.dev/)

# DoL Launcher v0.2.1-fix · 自动源修复版

**[Windows x64 · EXE · 14.86 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.1-fix/DoL-Launcher-v0.2.1-fix-Windows.exe)　｜　[Android ARM64 · APK · 8.73 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.1-fix/DoL-Launcher-v0.2.1-fix-Android-arm64-v8a.apk)**

[项目官网](https://dol-launcher.pages.dev/) · [版本说明](https://github.com/Skipod-crypto/DoL-Launcher/releases/tag/v0.2.1-fix) · [反馈问题](https://github.com/Skipod-crypto/DoL-Launcher/issues/new/choose) · [参与贡献](CONTRIBUTING.md)

非官方本地启动器，仅供成年玩家使用。请遵守原作者授权和所在平台规则。GitHub 的 Source code 是源码，不是安装包。

## 本次修复

- 修复了 v0.2.1 中「权限已开，但获取版本仍为空」的问题。在线功能开启时，启动器从预设上游查询版本，不再要求每个文件都在后台逐个登记。旧版不会自动变成修复版，请下载带 `-fix` 的安装包。
- 恢复模组索引和「可直装」筛选。没有可校验附件或不匹配当前游戏版本的条目显示为「仅索引」，不会当作可安装文件。
- 保留签名开关、维护模式、公告、模组冲突提示和像素画板。策略无效或过期时关闭在线功能，本地游戏和存档仍可用。

**下载来源与隐私**：安装包不含游戏本体或第三方模组。在线查询和下载可能连接 GitHub 和第三方下载服务，对方可见 IP 和请求路径。自动来源并非逐项人工审核；SHA-256 校验用于确认文件一致性，不能保证脚本安全或授权。仅使用可信且有权使用的内容。

## 升级前请先导出重要存档

- **Windows x64**：退出旧版，备份整个 `data-alpha`，再将新 EXE 放到旧版旁边。不要同时运行两个版本。
- **Android 7.0+ · ARM64**：APK 沿用 v0.2.1 的包名和签名，内部版本编号从 5 升至 6。直接打开 APK 并确认系统提示更新，**不要先卸载或清除应用数据**。通常不能直接降级。

已验证公开版本目录、文件摘要和 APK 签名。安卓真机覆盖升级、所有第三方附件的下载及运行兼容性未逐项验证。

## 添加已有游戏和模组

| 手头的文件 | 添加方式 |
| --- | --- |
| Windows 上已解压的游戏目录 | 「添加游戏 → 本机扫描 → 浏览」，选择包含 `Degrees of Lewdity.html` 的文件夹，扫描后点「添加」。只登记路径，不移动原文件。 |
| 完整游戏 ZIP | Windows 选「添加游戏 → 本地 ZIP」，安卓选「添加游戏 → 本地导入」。入口 `Degrees of Lewdity.html` 应在根目录或一层子目录内。 |
| 安卓游戏 APK | 「添加游戏 → 本地导入 → 选择 APK / ZIP → 导入启动器」。仅支持包含可识别 DoL 网页资源的 APK，不会自动补齐单独发布的附件。 |
| 模组或美化 ZIP | 先选定游戏版本，再到「模组管理 → 从本地导入 ZIP」。不要解压，也不要当成游戏安装。 |

在模组管理中手动启用本地 ZIP。清空搜索和筛选后可上下排序，通常先放前置，再放依赖。重启游戏后生效。Windows 需要 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)，安卓建议更新 Android System WebView。

## 备份与迁移存档

每个登记版本使用独立的本地端口。直接打开 HTML、用普通浏览器玩、从启动器启动或打开独立安装的游戏，看到的存档可能不同。找不到存档时，先确认原来是从哪个入口、哪个版本进去的。

- **电脑和手机之间换设备**：在原游戏内导出 `.save`，把文件传到另一台设备，在目标游戏内导入并读档确认。启动器里的「归档 .save 文件」只保存文件副本，不会写入游戏槽位。
- **同一个启动器内迁移整组槽位**：先关闭游戏，选中源版本，在「存档管理」点「备份当前版本」。再切到目标版本，找到刚才的快照，点「恢复至当前版本」。**会替换目标版本的全部槽位，不会合并。** 恢复前会先创建目标快照；若超时，先进入游戏核对，不要连续覆盖。
- **快照范围**：只包含 IndexedDB 中的 `saves` 和 `details`，不包含全部设置、旁加载模组或浏览器资料。跨版本、跨模组组合不保证兼容，重要存档请额外导出到应用外。

## 安装包 SHA-256

```text
0e01b13970bae0f54261e0e33fda7e31acd5c5b08223fc8849b180a6ad9f1b95  DoL-Launcher-v0.2.1-fix-Windows.exe
91928531ea5dfe8d1e5d04ab55592bb1ef2d54175f70b39ddc1733ac3602ea4c  DoL-Launcher-v0.2.1-fix-Android-arm64-v8a.apk
```

## 源码与许可

[Windows 0.2.1-fix](https://github.com/Skipod-crypto/DoL-Launcher/tree/v0.2.1-fix/desktop) · [Android 0.2.1-fix](https://github.com/Skipod-crypto/DoL-Launcher/tree/aab7ca1b4278146d197864c3b23392dcdeff5e04/android) · [MIT 许可证](LICENSE)

DoL Launcher 的原创代码及配套文档采用 [MIT 许可证](LICENSE)。使用、修改或分发时，请在软件副本或实质性部分中保留版权和许可声明。第三方依赖、游戏、模组及 Wiki 内容不因本项目采用 MIT 而改变原有许可。

索引取自 [Degrees of Lewdity CN《模组列表》修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，整理后的名称、作者和跳转索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与模组遵循各自的许可。

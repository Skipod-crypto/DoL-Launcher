[![DoL Launcher · 旧档照玩，新版另开。· MIT](docs/screenshots/banner.png)](https://dol-launcher.pages.dev/)

# DoL Launcher v0.2.3-Xmas · 圣诞雪夜与模组兼容性更新

**[Windows x64 · EXE · 15.06 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.3-Xmas/DoL-Launcher-v0.2.3-Xmas-Windows.exe)　｜　[Android ARM64 · APK · 8.87 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.3-Xmas/DoL-Launcher-v0.2.3-Xmas-Android-arm64-v8a.apk)**

[项目官网](https://dol-launcher.pages.dev/) · [版本说明](https://github.com/Skipod-crypto/DoL-Launcher/releases/tag/v0.2.3-Xmas) · [反馈问题](https://github.com/Skipod-crypto/DoL-Launcher/issues/new/choose) · [参与贡献](CONTRIBUTING.md)

非官方本地启动器，仅供成年玩家使用。请遵守原作者授权和所在平台规则。GitHub 的 Source code 是源码，不是安装包。

## 更新内容

- 模组市场和美化中心可离线浏览内置索引，未添加游戏也能搜索。选定版本并通过下载权限检查后，会显示匹配的可下载附件。
- 支持枯木逢春 MODPACK 主包。DoL 0.5.12.13 对应 v2.5.8，需枫桦框架 ≥ 5.6.1。DoL 0.5.13.8 对应 v3.1.7，需枫桦框架 ≥ 5.6.5。请先启用前置，再启用主包，按作者要求完成验证。
- 「美化中心」和「模组管理」都可导入 ZIP 或 MODPACK。支持带外层目录的 ZIP、只嵌套一个模组的压缩包和 img/ 目录下的纯 PNG 图片包。多个模组请先解压再分别导入。
- 新增「圣诞雪夜」主题。点击首页的雪花或在「设置 → 启动器主题」切换，默认保留经典星夜。
- 在线资源改用黑名单。保留来源、版本和 SHA-256 校验。请只安装可信且有权使用的资源。

## 遇到闪退时

1. 先在游戏内导出重要存档，保存到应用外并核对文件。不要通过卸载或清除应用数据排查。
2. 更新系统 WebView 或 WebView2，重启设备，关闭其他占用大量内存的应用。
3. 记录模组顺序，逐个停用最近添加的外部模组。用新游戏复测同一步骤，避免覆盖已有存档。
4. 若仍能复现，打开「设置 → 复制诊断信息」。反馈时附上设备型号、系统、整合包完整版本、触发步骤和复现次数。只提供必要的诊断，不附存档或账号信息。

**下载来源与隐私**：安装包不含游戏本体或第三方模组。在线查询和下载可能连接 GitHub 和第三方下载服务，对方可见 IP 和请求路径。自动来源并非逐项人工审核；SHA-256 校验用于确认文件一致性，不能保证脚本安全或授权。仅使用可信且有权使用的内容。

## 升级前请先导出重要存档

- **Windows x64**：退出旧版，备份整个 `data-alpha`，再将新 EXE 放到旧版旁边。不要同时运行两个版本。
- **Android 7.0+ · ARM64**：APK 沿用上一版的包名和签名，内部版本编号从 6 升至 7。直接打开 APK 并确认系统提示更新，**不要先卸载或清除应用数据**。通常不能直接降级。

已核对安装包摘要和 APK 签名。四个 Lyra 整合包在独立 WebView2 环境中进入了游戏首屏。安卓真机覆盖安装、iQOO 12 闪退和长时间游玩仍需验证。

## 添加已有游戏和模组

| 手头的文件 | 添加方式 |
| --- | --- |
| Windows 上已解压的游戏目录 | 「添加游戏 → 本机扫描 → 浏览」，选择包含 `Degrees of Lewdity.html` 的文件夹，扫描后点「添加」。只登记路径，不移动原文件。 |
| 完整游戏 ZIP | Windows 选「添加游戏 → 本地 ZIP」，安卓选「添加游戏 → 本地导入」。入口 `Degrees of Lewdity.html` 应在根目录或一层子目录内。 |
| 安卓游戏 APK | 「添加游戏 → 本地导入 → 选择 APK / ZIP → 导入启动器」。仅支持包含可识别 DoL 网页资源的 APK，不会自动补齐单独发布的附件。 |
| 模组或美化包 | 选定游戏版本后，到「模组管理」或「美化中心」选择「导入模组或美化包」。支持 ZIP 和 MODPACK。 |

在模组管理中手动启用已导入的模组。清空搜索和筛选后可上下排序，通常先放前置，再放依赖。重启游戏后生效。Windows 需要 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)，安卓建议更新 Android System WebView。

## 备份与迁移存档

每个登记版本使用独立的本地端口。直接打开 HTML、用普通浏览器玩、从启动器启动或打开独立安装的游戏，看到的存档可能不同。找不到存档时，先确认原来是从哪个入口、哪个版本进去的。

- **电脑和手机之间换设备**：在原游戏内导出 `.save`，把文件传到另一台设备，在目标游戏内导入并读档确认。启动器里的「归档 .save 文件」只保存文件副本，不会写入游戏槽位。
- **同一个启动器内迁移整组槽位**：先关闭游戏，选中源版本，在「存档管理」点「备份当前版本」。再切到目标版本，找到刚才的快照，点「恢复至当前版本」。**会替换目标版本的全部槽位，不会合并。** 恢复前会先创建目标快照；若超时，先进入游戏核对，不要连续覆盖。
- **快照范围**：只包含 IndexedDB 中的 `saves` 和 `details`，不包含全部设置、旁加载模组或浏览器资料。跨版本、跨模组组合不保证兼容，重要存档请额外导出到应用外。

## 安装包 SHA-256

```text
3b120864963dc5ce53eb268ed9970172a3ffc29bc20a15dc9f80b56811514c67  DoL-Launcher-v0.2.3-Xmas-Windows.exe
63e9fa3e851ba22c1c6bc82b586832aaa4a7fa3b06bb331a92553915f93c6673  DoL-Launcher-v0.2.3-Xmas-Android-arm64-v8a.apk
```

## 源码与许可

[Windows 0.2.3-Xmas](https://github.com/Skipod-crypto/DoL-Launcher/tree/v0.2.3-Xmas/desktop) · [Android 0.2.3-Xmas](https://github.com/Skipod-crypto/DoL-Launcher/tree/fce10508ebe8e73759fbaa6b08a55d85cca84dda/android) · [MIT 许可证](LICENSE)

DoL Launcher 的原创代码及配套文档采用 [MIT 许可证](LICENSE)。使用、修改或分发时，请在软件副本或实质性部分中保留版权和许可声明。第三方依赖、游戏、模组及 Wiki 内容不因本项目采用 MIT 而改变原有许可。

索引取自 [Degrees of Lewdity CN《模组列表》修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，整理后的名称、作者和跳转索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与模组遵循各自的许可。

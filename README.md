[![DoL Launcher · 旧档照玩，新版另开。· MIT](docs/screenshots/banner.png)](https://dol-launcher.pages.dev/)

# DoL Launcher v0.2.1 · 安全增强版

**[Windows x64 · EXE · 14.77 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.1/DoL-Launcher-v0.2.1-Windows.exe)　｜　[Android ARM64 · APK · 8.58 MiB](https://github.com/Skipod-crypto/DoL-Launcher/releases/download/v0.2.1/DoL-Launcher-v0.2.1-Android-arm64-v8a.apk)**

[项目官网](https://dol-launcher.pages.dev/) · [版本说明](https://github.com/Skipod-crypto/DoL-Launcher/releases/tag/v0.2.1) · [反馈问题](https://github.com/Skipod-crypto/DoL-Launcher/issues/new/choose) · [参与贡献](CONTRIBUTING.md)

非官方本地启动器，仅供成年玩家使用。请遵守原作者授权和所在平台规则。GitHub 的 Source code 是源码，不是安装包。

## 有什么变化？

- **Windows 深色窗口栏**：移除白色系统标题栏，支持拖动、双击最大化、还原、最小化和关闭。游戏窗口保持原样。
- **签名下载目录**：启动时、回到前台及前台约每 5 分钟检查分平台公告和策略。验证失败、过期或维护时暂停在线获取，不限制本地游戏与存档。初始目录为空，资源须经审核后单独开放。
- **源码整理**：移除旧版 Python 启动器、旧界面和相关测试，保留独立的前端测试工具。

- **模组冲突提示**：在「模组管理」点「只看冲突」，查看同名、别名、互斥声明和图片路径重叠。红色标记会指出涉及的模组和原因，不会自动停用或删除文件。图片覆盖有时是有意的，静态检查也不能识别所有脚本冲突。
- **像素画板**：电脑从侧栏进入，安卓在「更多」里打开。支持 PNG 画层、参考底图、取色、撤销及实时叠图预览。按已有路径保存为当前版本的独立覆盖层，重启游戏后查看，可撤下覆盖。预览不模拟全部游戏染色与动画，新路径不会自动注册装备。
- **本地优先**：保留多版本、模组排序和存档管理。当前在线下载默认暂停。请从本地导入你有权使用的文件。启动器不包含游戏、第三方模组或玩家存档。

## 安装与升级

请先把重要存档导出到应用外并确认能读取。

- **Windows x64**：首次使用请将 EXE 放在可写的独立文件夹。升级时先退出旧版并备份整个 `data-alpha`，再把新 EXE 放到旧版旁边，不要同时运行两个版本。
- **Android 7.0+ · ARM64**：选择已签名 APK。包名和证书与 Alpha 2 相同，版本编号为 5。直接打开并确认系统提示更新，**不要先卸载旧版或清除数据**。如安装冲突，请先保留旧应用和存档。

已完成离线测试和模拟界面检查；安卓真机覆盖升级、不同美化组合的实际显示仍待验证。请仅加载可信文件，模组可执行脚本。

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
f24925c68c347da7d9e7eb62e851bdeff5e630010a404b404703d8581ee94ba4  DoL-Launcher-v0.2.1-Windows.exe
ae8ccd96952a4e42eaf6dc3ab6eee02a1bc979e9a29db05b883d4f4366a27f4f  DoL-Launcher-v0.2.1-Android-arm64-v8a.apk
```

## 源码与许可

[Windows 0.2.1](https://github.com/Skipod-crypto/DoL-Launcher/tree/v0.2.1/desktop) · [Android 0.2.1](https://github.com/Skipod-crypto/DoL-Launcher/tree/eb364a1370ca46f01852987cbb37c9f9f4a84b13/android) · [MIT 许可证](LICENSE)

DoL Launcher 的原创代码及配套文档采用 [MIT 许可证](LICENSE)。使用、修改或分发时，请在软件副本或实质性部分中保留版权和许可声明。第三方依赖、游戏、模组及 Wiki 内容不因本项目采用 MIT 而改变原有许可。

历史索引仅作测试资料。索引取自 [Degrees of Lewdity CN《模组列表》修订 16777](https://degreesoflewditycn.miraheze.org/wiki/模组列表?oldid=16777)，整理后的名称、作者和跳转索引沿用 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。游戏与模组遵循各自的许可。

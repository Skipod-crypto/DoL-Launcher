# 参与 DoL Launcher

欢迎补充使用说明、报告可复现的问题，或提交小范围改进。先[搜索已有反馈](https://github.com/Skipod-crypto/DoL-Launcher/issues)，相同问题可直接补充系统版本与复现差异。

启动器的原创代码及文档采用 [MIT 许可证](LICENSE)。提交前请确认你有权按此许可贡献相应内容。引用第三方资料时请标明来源并保留原许可，Wiki 索引仍遵循 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)。

## 选对分支

| 改动 | 从哪里开始 | PR 目标 |
| --- | --- | --- |
| Windows 桌面版、通用文档 | [桌面构建说明](desktop/README.md) | `main` |
| Android、APK 导入和系统安装器 | [安卓构建说明](https://github.com/Skipod-crypto/DoL-Launcher/tree/feature/android-arm64/android) | `feature/android-arm64` |

安卓分支也使用 `desktop/src` 和 `desktop/ui`。涉及共享逻辑时，请在 PR 里列出受影响的平台和另一个分支是否需要同步。历史 Python 版不是当前桌面版的运行入口。

## 怎么验证

- **文档**：检查 GitHub 渲染、相对链接和下载目标。纯文档变更不要求重新打包。
- **程序**：按对应平台的构建说明执行测试。写明运行的命令、设备和结果，把模拟测试、真机验证和未测部分分开。
- **游戏和存档**：只用隔离的测试副本。改动版本切换、备份或恢复时，至少验证两个不同版本的存档能否在关闭、重新启动后分别读回。
- **资源**：说明上游来源与校验依据。不要提交游戏包、第三方模组、真实存档、浏览器资料、`data-alpha`、签名材料、令牌或个人路径。

提交前检查 `git diff --check` 和 `git diff --cached --stat`。一次 PR 聚焦一个问题；会改变数据格式或影响旧版升级的改动，请先开 Issue 讨论兼容方案。

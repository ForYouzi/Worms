# 桌面版发布

[[English|Releases]]

## 检查构建

提交拉取请求或向 `main` 推送后，**Desktop CI** 会在 Linux x86-64、Apple 芯片和 Windows x86-64 上构建并测试。自动化任务检查 Wiki、打包测试样例、Rust 格式和工作流生成结果。在 Linux 或 macOS 上使用 Python 3.11 或更高版本运行 `script/test-desktop-release`，即可在本地测试发布规则。

## 发布版本

只有推送符合 `vX.Y.Z` 格式的标签才会触发发布流程。标签必须指向 `main` 当前的最新提交，该提交的四个桌面版 CI 任务必须全部通过。版本号、Worms 应用名称和 `worms` 二进制文件名须与桌面程序清单一致。缺少检查、在生产依赖检查中发现 AI 实现或软件包检查失败，都会阻止发布。

各运行器会解压归档并检查编辑器和启动器。发布任务会重新下载草稿中的文件，核对 `SHA256SUMS` 后才公开发布。该任务不会替换已有的草稿或正式版本。重试之前，请先检查失败的任务及相关草稿。

## 验证下载

从同一版本下载归档和 `SHA256SUMS`。将相应行与 `shasum -a 256 FILE` 或 `Get-FileHash FILE -Algorithm SHA256` 的结果比较。macOS ZIP 包内的应用使用临时签名，未经公证。Linux 压缩包和 Windows ZIP 均未签名。校验和可以验证文件内容，但不能验证发布者身份。

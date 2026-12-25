# 桌面版发布

[English](https://github.com/ForYouzi/Worms/wiki/Releases)

## 检查构建

提交拉取请求或向 `main` 推送后，**Desktop CI** 会在 Linux x86-64、Apple 芯片和 Windows x86-64 上构建并测试。Windows 的构建和测试在两个任务中同时进行。自动化任务检查 Wiki、打包测试样例、依赖项和 Rust 格式。在 Linux 或 macOS 上使用 Python 3.11 或更高版本运行 `script/test-desktop-release`，即可在本地测试发布规则。

## 使用 ww 打开文件

请先解压再启动 Worms。不要单独移动编辑器或启动器。

- **macOS：** 将 `Worms.app` 移至“应用程序”。在命令面板中搜索 **Install ww**，将应用内的启动器链接到 `/usr/local/bin/ww`。
- **Linux：** 直接运行 `Worms/bin/ww`，或使用 **Install ww** 创建 `~/.local/bin/ww`。
- **Windows：** 将解压后的 `Worms/bin` 文件夹加入 `PATH`，其中包含 `ww.exe`。编辑器中的命令会检查启动器，但不会修改 `PATH`。

如果命令无法创建链接，请在 `PATH` 中选择有写入权限的文件夹，手动将启动器链接到该目录。Worms 不会请求管理员权限，也不会覆盖无关文件。打开新终端，试试 `ww .`、`ww "my file.txt"` 或 `ww src/main.rs:42:1`。

## 发布版本

只有推送符合 `vX.Y.Z` 格式的标签才会触发发布流程。标签必须指向 `main` 当前的最新提交，该提交的四个桌面版 CI 任务必须全部通过。版本号、Worms 应用名称和 `worms` 二进制文件名须与桌面程序清单一致。缺少检查、在生产依赖检查中发现 AI 实现或软件包检查失败，都会阻止发布。

各运行器会解压归档并检查编辑器和启动器。发布任务会重新下载草稿中的文件，核对 `SHA256SUMS` 后才公开发布。该任务不会替换已有的草稿或正式版本。重试之前，请先检查失败的任务及相关草稿。

## 验证下载

从同一版本下载归档和 `SHA256SUMS`。将相应行与 `shasum -a 256 FILE` 或 `Get-FileHash FILE -Algorithm SHA256` 的结果比较。macOS ZIP 包内的应用使用临时签名，未经公证。Linux 压缩包和 Windows ZIP 均未签名。校验和可以验证文件内容，但不能验证发布者身份。

# 构建与运行

[English](https://github.com/ForYouzi/Worms/wiki/Development)

## 准备系统

安装 [rustup](https://rustup.rs/) 和 CMake。在仓库根目录运行命令，以便 Cargo 读取 `rust-toolchain.toml` 并让开发版本找到资源文件。

- macOS：首次打开 Xcode 时安装所需组件。使用完整版 Xcode 的开发者目录。若缺少 Metal 编译器，可运行 `cargo run --locked -p zed --features gpui_platform/runtime_shaders`。
- Linux：先查看 `script/linux` 中适用于当前发行版的构建依赖，再安装这些依赖。
- Windows：使用 Visual Studio 开发者终端。安装 MSVC C++ 构建工具、含 Spectre 缓解措施的库和 Windows SDK。

## 运行编辑器

桌面程序的 Cargo 包名为 `zed`，生成的可执行文件名为 `worms`。运行 `cargo run --locked -p zed -- --user-data-dir target/demo README.md`，使用独立的开发配置打开文件。测试时请勿更改个人设置。

## 检查更改

修改工作区后，运行 `cargo test --locked -p workspace` 进行测试，运行 `./script/clippy -p workspace` 检查代码。请将包名换成实际修改的包。界面更改应测试键盘和鼠标操作，并附上不含私人路径的截图。性能更改应说明工作负载、构建配置和测量结果。

文档检查方法见[发布 Wiki](https://github.com/ForYouzi/Worms/wiki/Publishing-zh-CN)。

## 比较本地构建

在 macOS 上，从仓库根目录运行 `script/desktop-benchmark --base BASE --candidate CANDIDATE`。两个目录都必须包含名为 `editor` 和 `cli` 的文件。使用相同的 `release-fast` 构建参数。脚本使用全新配置，打开 12 个各有 1,000 行的文件。脚本交替启动两个版本，丢弃各自的一次预热结果，再各测量五次。首帧渲染完成三秒后采集常驻内存。

下表是一次在 Apple 芯片上比较 `cb38974` 版本的 Zed 和本地 Worms 开发版的结果。时间存在波动，3 毫秒的差异不足以说明启动变快。gzip 大小只包括移除符号后的编辑器和启动器，并非发布版 ZIP 包的大小。

| 测量项                     | Zed                               | Worms                             |
| -------------------------- | --------------------------------- | --------------------------------- |
| 首帧时间（毫秒）           | 232, 228, 332, 252, 248           | 205, 225, 348, 254, 245           |
| 常驻内存（MiB）            | 231.9, 233.1, 234.6, 233.2, 232.0 | 214.5, 213.5, 216.6, 214.1, 215.4 |
| 移除符号后的编辑器（字节） | 341,767,800                       | 277,268,856                       |
| 两个程序的 gzip 包（字节） | 127,624,429                       | 103,291,550                       |

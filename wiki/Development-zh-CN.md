# 构建与运行

[[English|Development]]

## 准备系统

安装 [rustup](https://rustup.rs/) 和 CMake。在仓库根目录运行命令，以便 Cargo 读取 `rust-toolchain.toml` 并让开发版本找到资源文件。

- macOS：首次打开 Xcode 时安装所需组件。使用完整版 Xcode 的开发者目录。若缺少 Metal 编译器，可运行 `cargo run --locked -p zed --features gpui_platform/runtime_shaders`。
- Linux：先查看 `script/linux` 中适用于当前发行版的构建依赖，再安装这些依赖。
- Windows：使用 Visual Studio 开发者终端。安装 MSVC C++ 构建工具、含 Spectre 缓解措施的库和 Windows SDK。

## 运行编辑器

桌面程序的 Cargo 包名为 `zed`。运行 `cargo run --locked -p zed -- --user-data-dir target/demo README.md`，使用独立的开发配置打开文件。测试时请勿更改个人设置。

## 检查更改

修改工作区后，运行 `cargo test --locked -p workspace` 进行测试，运行 `./script/clippy -p workspace` 检查代码。请将包名换成实际修改的包。界面更改应测试键盘和鼠标操作，并附上不含私人路径的截图。性能更改应说明工作负载、构建配置和测量结果。

文档检查方法见[[发布 Wiki|Publishing-zh-CN]]。

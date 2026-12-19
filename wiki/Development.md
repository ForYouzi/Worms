# Build and run

[[简体中文|Development-zh-CN]]

## Prepare your system

Install [rustup](https://rustup.rs/) and CMake. Run commands from the repository root so Cargo reads `rust-toolchain.toml` and development builds can find their assets.

- macOS: open Xcode once to install its components. Use the full Xcode developer directory. If the Metal compiler is unavailable, use `cargo run --locked -p zed --features gpui_platform/runtime_shaders`.
- Linux: review `script/linux` for your distribution's build dependencies before installing them.
- Windows: use a Visual Studio developer shell with MSVC C++ build tools, Spectre-mitigated libraries and the Windows SDK.

## Run the editor

The desktop Cargo package is named `zed`. To open a file in an isolated development profile, run `cargo run --locked -p zed -- --user-data-dir target/demo README.md`. Avoid changing personal settings in a test session.

## Check a change

Use `cargo test --locked -p workspace` for workspace changes. Run `./script/clippy -p workspace` for lint checks. Substitute the package you changed. For visual changes, test keyboard and pointer input and attach screenshots without private paths. For performance changes, report the workload, build profile and measurements.

See [[Wiki publishing|Publishing]] for documentation checks.

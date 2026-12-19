# Build and run

[简体中文](https://github.com/ForYouzi/Worms/wiki/Development-zh-CN)

## Prepare your system

Install [rustup](https://rustup.rs/) and CMake. Run commands from the repository root so Cargo reads `rust-toolchain.toml` and development builds can find their assets.

- macOS: open Xcode once to install its components. Use the full Xcode developer directory. If the Metal compiler is unavailable, use `cargo run --locked -p zed --features gpui_platform/runtime_shaders`.
- Linux: review `script/linux` for your distribution's build dependencies before installing them.
- Windows: use a Visual Studio developer shell with MSVC C++ build tools, Spectre-mitigated libraries and the Windows SDK.

## Run the editor

The desktop Cargo package is named `zed` and builds the `worms` executable. To open a file in an isolated development profile, run `cargo run --locked -p zed -- --user-data-dir target/demo README.md`. Avoid changing personal settings in a test session.

## Check a change

Use `cargo test --locked -p workspace` for workspace changes. Run `./script/clippy -p workspace` for lint checks. Substitute the package you changed. For visual changes, test keyboard and pointer input and attach screenshots without private paths. For performance changes, report the workload, build profile and measurements.

See [Wiki publishing](https://github.com/ForYouzi/Worms/wiki/Publishing) for documentation checks.

## Compare local builds

On macOS, run `script/desktop-benchmark --base BASE --candidate CANDIDATE` from the checkout. Each directory must contain the same two filenames: `editor` and `cli`. Use identical `release-fast` flags. The script opens twelve 1,000-line files in a fresh profile, alternates launch order, discards one warmup per build and measures five starts. It samples resident memory three seconds after the first rendered frame.

One Apple Silicon comparison of Zed at `cb38974` and a local Worms development build gave these results. Times vary; the 3 ms difference does not establish a speedup. The gzip figures cover the stripped editor and launcher, not the release ZIP.

| Measurement             | Zed                               | Worms                             |
| ----------------------- | --------------------------------- | --------------------------------- |
| First frame (ms)        | 232, 228, 332, 252, 248           | 205, 225, 348, 254, 245           |
| Resident memory (MiB)   | 231.9, 233.1, 234.6, 233.2, 232.0 | 214.5, 213.5, 216.6, 214.1, 215.4 |
| Stripped editor (bytes) | 341,767,800                       | 277,268,856                       |
| Gzip pair (bytes)       | 127,624,429                       | 103,291,550                       |

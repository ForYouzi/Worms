# Maintain Worms

Own the requested work end to end. Make routine decisions, parallelize independent tasks, and report blockers with evidence. Preserve unrelated changes and user data.

## Develop

- Every issue must have a release milestone. Assign it before starting work.
- Every PR must link at least one issue. In the description, use `Closes #123` for each issue the merge completes and `Refs #123` for unfinished work.
- Work on a feature branch. Use one PR per release.
- Keep Worms account-free and free of built-in AI. Preserve Zed extension and language-server compatibility, Git, SSH, Vim and `ww`.
- Prefer `name.rs` over `mod.rs`. Avoid panics. Propagate or log errors instead of discarding them with `let _ =`.
- Avoid reentrant GPUI entity updates. Use GPUI executor timers in tests.
- Update both languages in `wiki/` when behavior changes. Never edit the published Wiki directly.

## Verify and ship

- Run `cargo run --locked -p zed` to launch Worms. On macOS without the Metal compiler, add `--features gpui_platform/runtime_shaders`.
- Test changed crates with `cargo test --locked -p <crate>`. Run `cargo fmt --all -- --check`, `./script/clippy --locked -p <crate>`, `script/desktop-release dependencies` and `script/test-wiki`. Exercise changed UI in the app.
- Keep commits focused. Use an imperative PR title without a commit prefix or trailing punctuation. Include test results, then `Release Notes:` with one bullet.
- When shipping is requested, merge only the reviewed head after all required checks pass. Verify main CI and Wiki publication before pushing a matching `vX.Y.Z` tag. Verify release assets and checksums.
- After each merge, delete the PR’s remote feature branch if it still points to the merged head. Never delete the default branch or a branch with new or unmerged work.
- Clean up task-owned builds, temporary files and processes. Keep shared caches, credentials and unmerged work.

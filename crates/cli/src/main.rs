#![allow(
    clippy::disallowed_methods,
    reason = "We are not in an async environment, so std::process::Command is fine"
)]
#![cfg_attr(
    any(target_os = "linux", target_os = "freebsd", target_os = "windows"),
    allow(dead_code)
)]

mod completions;

use crate::completions::Shell;

use anyhow::{Context as _, Result};
use clap::{CommandFactory, Parser};
use cli::{CliRequest, CliResponse, IpcHandshake, ipc::IpcOneShotServer};
use parking_lot::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::ExitStatus,
    sync::Arc,
    thread::{self, JoinHandle},
};
use tempfile::{NamedTempFile, TempDir};
use util::paths::{PathWithPosition, parse_path_with_position};
use walkdir::WalkDir;

use std::io::IsTerminal;

const URL_PREFIX: [&'static str; 5] = ["worms://", "http://", "https://", "file://", "ssh://"];

/// Release builds set `RELEASE_VERSION`; development builds report the package version.
const VERSION: &str = match option_env!("RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

#[cfg(any(target_os = "linux", target_os = "freebsd", test))]
const LINUX_EDITOR_LOCATIONS: [&str; 2] = ["../libexec/worms-editor", "./worms"];
#[cfg(any(target_os = "linux", target_os = "freebsd", test))]
const LINUX_EDITOR_NAMES: [&str; 2] = ["worms-editor", "worms"];
#[cfg(any(target_os = "windows", test))]
const WINDOWS_EDITOR_LOCATIONS: [&str; 2] = ["../Worms.exe", "./worms.exe"];
#[cfg(any(target_os = "windows", test))]
const WINDOWS_EDITOR_NAMES: [&str; 2] = ["Worms.exe", "worms.exe"];

/// Resolves `path` and accepts it only if the resolved file has one of `editor_names`,
/// so a link or override pointing at another editor is rejected.
fn worms_editor_path(path: &Path, editor_names: &[&str]) -> Result<PathBuf> {
    let editor_path = path
        .canonicalize()
        .with_context(|| format!("resolving {path:?}"))?;
    let file_name = editor_path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    let has_editor_name = editor_names.iter().any(|editor_name| {
        // Windows file names are case-insensitive.
        if cfg!(windows) {
            file_name.eq_ignore_ascii_case(editor_name)
        } else {
            file_name == *editor_name
        }
    });
    anyhow::ensure!(
        editor_path.is_file() && has_editor_name,
        "{editor_path:?} is not a Worms editor: expected a file named {}",
        editor_names.join(" or ")
    );
    Ok(editor_path)
}

fn locate_worms_editor(
    cli_path: &Path,
    possible_locations: &[&str],
    editor_names: &[&str],
) -> Result<PathBuf> {
    let directory = cli_path.parent().context("no parent path for cli")?;
    possible_locations
        .iter()
        .find_map(|location| {
            worms_editor_path(&directory.join(location), editor_names)
                .ok()
                .filter(|path| path != cli_path)
        })
        .with_context(|| {
            format!(
                "could not find a Worms editor at any of: {}",
                possible_locations.join(", ")
            )
        })
}

struct Detect;

trait InstalledApp {
    fn zed_version_string(&self) -> String;
    fn launch(&self, ipc_url: String, user_data_dir: Option<&str>) -> anyhow::Result<()>;
    fn run_foreground(
        &self,
        ipc_url: String,
        user_data_dir: Option<&str>,
    ) -> io::Result<ExitStatus>;
    fn path(&self) -> PathBuf;
}

#[derive(Parser, Debug)]
#[command(
    name = "ww",
    disable_version_flag = true,
    before_help = "The Worms command-line launcher.
This launcher is a separate binary that invokes Worms.

Examples:
    `ww`
          Simply opens Worms
    `ww .`
          Open the current folder in Worms
    `ww --foreground`
          Runs in foreground (shows all logs)
    `ww path-to-your-project`
          Open your project in Worms
    `ww path-to-file:12`
          Open a file at line 12
    `ww -n path-to-file `
          Open file/folder in a new window",
    after_help = "To read from stdin, append '-', e.g. 'ps axf | ww -'"
)]
struct Args {
    /// Wait for all of the given paths to be opened/closed before exiting.
    ///
    /// When opening a directory, waits until the created window is closed.
    #[arg(short, long)]
    wait: bool,
    /// Add files to the currently open workspace
    #[arg(short, long, overrides_with_all = ["new", "reuse", "existing", "classic"])]
    add: bool,
    /// Create a new workspace
    #[arg(short, long, overrides_with_all = ["add", "reuse", "existing", "classic"])]
    new: bool,
    /// Reuse an existing window, replacing its workspace
    #[arg(short, long, overrides_with_all = ["add", "new", "existing", "classic"], hide = true)]
    reuse: bool,
    /// Open in existing Worms window
    #[arg(short = 'e', long = "existing", overrides_with_all = ["add", "new", "reuse", "classic"])]
    existing: bool,
    /// Use the classic open behavior: new window for directories, reuse for files
    #[arg(long, hide = true, overrides_with_all = ["add", "new", "reuse", "existing"])]
    classic: bool,
    /// Sets a custom directory for all user data (e.g., database, extensions, logs).
    /// This overrides the default platform-specific data directory location:
    #[cfg_attr(target_os = "macos", doc = "`~/Library/Application Support/Worms`.")]
    #[cfg_attr(target_os = "windows", doc = "`%LOCALAPPDATA%\\Worms`.")]
    #[cfg_attr(
        not(any(target_os = "windows", target_os = "macos")),
        doc = "`$XDG_DATA_HOME/worms`."
    )]
    #[arg(long, value_name = "DIR", value_hint = clap::ValueHint::DirPath)]
    user_data_dir: Option<String>,
    /// The paths to open in Worms (space-separated).
    ///
    /// Use `path:line:column` syntax to open a file at the given line and column.
    #[arg(trailing_var_arg = true, value_hint = clap::ValueHint::AnyPath)]
    paths_with_position: Vec<String>,
    /// Print the Worms version and the app path.
    #[arg(short, long)]
    version: bool,
    /// Run Worms in the foreground (useful for debugging)
    #[arg(long)]
    foreground: bool,
    /// Custom path to Worms.app or the worms binary
    #[arg(long)]
    worms: Option<PathBuf>,
    /// Run Worms in dev-server mode
    #[arg(long)]
    dev_server_token: Option<String>,
    /// The username and WSL distribution to use when opening paths. If not specified,
    /// Worms will attempt to open the paths directly.
    ///
    /// The username is optional, and if not specified, the default user for the distribution
    /// will be used.
    ///
    /// Example: `me@Ubuntu` or `Ubuntu`.
    ///
    /// WARN: You should not fill in this field by hand.
    #[cfg(target_os = "windows")]
    #[arg(long, value_name = "USER@DISTRO")]
    wsl: Option<String>,
    /// Not supported in the ww launcher, only supported on the Worms binary
    /// Will attempt to give the correct command to run
    #[arg(long)]
    system_specs: bool,
    /// Print a JSON snapshot of the running Worms GPUI and platform state
    /// (windows, displays, frame scheduling, cursor), for debugging.
    #[arg(long)]
    debug_state: bool,
    /// Open the project in a dev container.
    ///
    /// Automatically triggers "Reopen in Dev Container" if a `.devcontainer/`
    /// configuration is found in the project directory.
    #[arg(long)]
    dev_container: bool,
    /// Pairs of file paths to diff. Can be specified multiple times.
    /// When directories are provided, recurses into them and shows all changed files in a single multi-diff view.
    #[arg(long, action = clap::ArgAction::Append, num_args = 2, value_names = ["OLD_PATH", "NEW_PATH"], value_hint = clap::ValueHint::AnyPath)]
    diff: Vec<String>,
    /// Generate shell completions for ww
    #[arg(long, value_names = ["SHELL"])]
    completions: Option<Shell>,

    /// Used for SSH/Git password authentication, to remove the need for netcat as a dependency,
    /// by having Worms act like netcat communicating over a Unix socket.
    #[arg(long, hide = true)]
    askpass: Option<String>,
}

/// Returns whether a `--diff` argument refers to an existing path, allowing a
/// trailing `:line:column` suffix (parsed later by the Zed side, matching how
/// regular `zed path:line:column` arguments are handled).
fn diff_path_exists(diff_path: &str) -> bool {
    Path::new(diff_path).exists() || PathWithPosition::parse_str(diff_path).path.exists()
}

fn expand_directory_diff_pairs(
    diff_pairs: Vec<[String; 2]>,
) -> anyhow::Result<(Vec<[String; 2]>, Vec<TempDir>)> {
    let mut expanded = Vec::new();
    let mut temp_dirs = Vec::new();

    for pair in diff_pairs {
        let left = PathBuf::from(&pair[0]);
        let right = PathBuf::from(&pair[1]);

        if left.is_dir() && right.is_dir() {
            let (mut pairs, temp_dir) = expand_directory_pair(&left, &right)?;
            expanded.append(&mut pairs);
            if let Some(temp_dir) = temp_dir {
                temp_dirs.push(temp_dir);
            }
        } else {
            expanded.push(pair);
        }
    }

    Ok((expanded, temp_dirs))
}

fn expand_directory_pair(
    left: &Path,
    right: &Path,
) -> anyhow::Result<(Vec<[String; 2]>, Option<TempDir>)> {
    let left_files = collect_files(left)?;
    let right_files = collect_files(right)?;

    let mut rel_paths = BTreeSet::new();
    rel_paths.extend(left_files.keys().cloned());
    rel_paths.extend(right_files.keys().cloned());

    let mut temp_dir = TempDir::new()?;
    let mut temp_dir_used = false;
    let mut pairs = Vec::new();

    for rel in rel_paths {
        match (left_files.get(&rel), right_files.get(&rel)) {
            (Some(left_path), Some(right_path)) => {
                pairs.push([
                    left_path.to_string_lossy().into_owned(),
                    right_path.to_string_lossy().into_owned(),
                ]);
            }
            (Some(left_path), None) => {
                let stub = create_empty_stub(&mut temp_dir, &rel)?;
                temp_dir_used = true;
                pairs.push([
                    left_path.to_string_lossy().into_owned(),
                    stub.to_string_lossy().into_owned(),
                ]);
            }
            (None, Some(right_path)) => {
                let stub = create_empty_stub(&mut temp_dir, &rel)?;
                temp_dir_used = true;
                pairs.push([
                    stub.to_string_lossy().into_owned(),
                    right_path.to_string_lossy().into_owned(),
                ]);
            }
            (None, None) => {}
        }
    }

    let temp_dir = if temp_dir_used { Some(temp_dir) } else { None };
    Ok((pairs, temp_dir))
}

fn collect_files(root: &Path) -> anyhow::Result<BTreeMap<PathBuf, PathBuf>> {
    let mut files = BTreeMap::new();

    for entry in WalkDir::new(root) {
        let entry = entry?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(root)
                .context("stripping directory prefix")?
                .to_path_buf();
            files.insert(rel, entry.into_path());
        }
    }

    Ok(files)
}

fn create_empty_stub(temp_dir: &mut TempDir, rel: &Path) -> anyhow::Result<PathBuf> {
    let stub_path = temp_dir.path().join(rel);
    if let Some(parent) = stub_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::File::create(&stub_path)?;
    Ok(stub_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use util::path;
    use util::paths::SanitizedPath;
    use util::test::TempTree;

    macro_rules! assert_path_eq {
        ($left:expr, $right:expr) => {
            assert_eq!(
                SanitizedPath::new(Path::new(&$left)),
                SanitizedPath::new(Path::new(&$right))
            )
        };
    }

    fn cwd() -> PathBuf {
        env::current_dir().unwrap()
    }

    static CWD_LOCK: Mutex<()> = Mutex::new(());

    fn with_cwd<T>(path: &Path, f: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
        let _lock = CWD_LOCK.lock();
        let old_cwd = cwd();
        env::set_current_dir(path)?;
        let result = f();
        env::set_current_dir(old_cwd)?;
        result
    }

    #[test]
    fn test_parse_non_existing_path() {
        // Absolute path
        let result = parse_path_with_position(path!("/non/existing/path.txt")).unwrap();
        assert_path_eq!(result, path!("/non/existing/path.txt"));

        // Other tests temporarily change the process directory inside with_cwd.
        let _lock = CWD_LOCK.lock();
        let path = cwd().join(path!("non/existing/path.txt"));
        let expected = path.to_string_lossy().to_string();
        let result = parse_path_with_position(&expected).unwrap();
        assert_path_eq!(result, expected);

        // Relative path
        let result = parse_path_with_position(path!("non/existing/path.txt")).unwrap();
        assert_path_eq!(result, expected)
    }

    #[test]
    fn test_parse_existing_path() {
        let temp_tree = TempTree::new(json!({
            "file.txt": "",
        }));
        let file_path = temp_tree.path().join("file.txt");
        let expected = file_path.to_string_lossy().to_string();

        // Absolute path
        let result = parse_path_with_position(file_path.to_str().unwrap()).unwrap();
        assert_path_eq!(result, expected);

        // Relative path
        let result = with_cwd(temp_tree.path(), || parse_path_with_position("file.txt")).unwrap();
        assert_path_eq!(result, expected);
    }

    // NOTE:
    // While POSIX symbolic links are somewhat supported on Windows, they are an opt in by the user, and thus
    // we assume that they are not supported out of the box.
    #[cfg(not(windows))]
    #[test]
    fn test_parse_symlink_file() {
        let temp_tree = TempTree::new(json!({
            "target.txt": "",
        }));
        let target_path = temp_tree.path().join("target.txt");
        let symlink_path = temp_tree.path().join("symlink.txt");
        std::os::unix::fs::symlink(&target_path, &symlink_path).unwrap();

        // Absolute path
        let result = parse_path_with_position(symlink_path.to_str().unwrap()).unwrap();
        assert_eq!(result, target_path.to_string_lossy());

        // Relative path
        let result =
            with_cwd(temp_tree.path(), || parse_path_with_position("symlink.txt")).unwrap();
        assert_eq!(result, target_path.to_string_lossy());
    }

    #[cfg(not(windows))]
    #[test]
    fn test_parse_symlink_dir() {
        let temp_tree = TempTree::new(json!({
            "some": {
                "dir": { // symlink target
                    "ec": {
                        "tory": {
                            "file.txt": "",
        }}}}}));

        let target_file_path = temp_tree.path().join("some/dir/ec/tory/file.txt");
        let expected = target_file_path.to_string_lossy();

        let dir_path = temp_tree.path().join("some/dir");
        let symlink_path = temp_tree.path().join("symlink");
        std::os::unix::fs::symlink(&dir_path, &symlink_path).unwrap();

        // Absolute path
        let result =
            parse_path_with_position(symlink_path.join("ec/tory/file.txt").to_str().unwrap())
                .unwrap();
        assert_eq!(result, expected);

        // Relative path
        let result = with_cwd(temp_tree.path(), || {
            parse_path_with_position("symlink/ec/tory/file.txt")
        })
        .unwrap();
        assert_eq!(result, expected);
    }

    #[test]
    fn worms_launcher_accepts_ww_dot_spaced_paths_and_line_numbers() {
        assert_eq!(Args::command().get_name(), "ww");

        let args = Args::try_parse_from(["ww"]).unwrap();
        assert!(args.paths_with_position.is_empty());

        let args =
            Args::try_parse_from(["ww", ".", "notes dir/todo list.md:12", "src/main.rs:40:2"])
                .unwrap();
        assert_eq!(
            args.paths_with_position,
            [".", "notes dir/todo list.md:12", "src/main.rs:40:2"]
        );
    }

    #[test]
    fn worms_launcher_resolves_dot_and_spaced_path_with_line_number() {
        let temp_tree = TempTree::new(json!({
            "notes dir": {
                "todo list.md": "",
            },
        }));

        let result = with_cwd(temp_tree.path(), || parse_path_with_position(".")).unwrap();
        assert_path_eq!(result, temp_tree.path().to_string_lossy().to_string());

        let result = with_cwd(temp_tree.path(), || {
            parse_path_with_position(path!("notes dir/todo list.md:12"))
        })
        .unwrap();
        let parsed = PathWithPosition::parse_str(&result);
        assert_path_eq!(
            parsed.path,
            temp_tree.path().join("notes dir").join("todo list.md")
        );
        assert_eq!(parsed.row, Some(12));
    }

    #[test]
    fn worms_launcher_rejects_removed_zed_options() {
        assert_eq!(
            Args::try_parse_from(["ww", "--uninstall"])
                .unwrap_err()
                .kind(),
            clap::error::ErrorKind::UnknownArgument
        );
        assert_eq!(
            Args::try_parse_from(["ww", "--zed", "/Applications/Zed.app"])
                .unwrap_err()
                .kind(),
            clap::error::ErrorKind::UnknownArgument
        );

        let args = Args::try_parse_from(["ww", "--worms", "/Applications/Worms.app", "."]).unwrap();
        assert_eq!(args.worms, Some(PathBuf::from("/Applications/Worms.app")));
        assert_eq!(args.paths_with_position, ["."]);
    }

    // Verbatim Windows temp paths do not resolve `..`, so the layouts are checked on Unix.
    #[cfg(not(windows))]
    #[test]
    fn worms_launcher_finds_packaged_and_dev_editors() {
        let temp_tree = TempTree::new(json!({
            "linux": { "bin": { "ww": "" }, "libexec": { "worms-editor": "" } },
            "windows": { "Worms": { "Worms.exe": "", "bin": { "ww.exe": "" } } },
            "target": { "cli": "", "worms": "", "cli.exe": "", "worms.exe": "" },
        }));
        let root = temp_tree.path();
        let linux_editor = root.join("linux/libexec/worms-editor");

        assert_eq!(
            locate_worms_editor(
                &root.join("linux/bin/ww"),
                &LINUX_EDITOR_LOCATIONS,
                &LINUX_EDITOR_NAMES
            )
            .unwrap(),
            linux_editor
        );
        assert_eq!(
            locate_worms_editor(
                &root.join("target/cli"),
                &LINUX_EDITOR_LOCATIONS,
                &LINUX_EDITOR_NAMES
            )
            .unwrap(),
            root.join("target/worms")
        );
        assert_eq!(
            locate_worms_editor(
                &root.join("windows/Worms/bin/ww.exe"),
                &WINDOWS_EDITOR_LOCATIONS,
                &WINDOWS_EDITOR_NAMES
            )
            .unwrap(),
            root.join("windows/Worms/Worms.exe")
        );
        assert_eq!(
            locate_worms_editor(
                &root.join("target/cli.exe"),
                &WINDOWS_EDITOR_LOCATIONS,
                &WINDOWS_EDITOR_NAMES
            )
            .unwrap(),
            root.join("target/worms.exe")
        );
        assert_eq!(
            worms_editor_path(&linux_editor, &LINUX_EDITOR_NAMES).unwrap(),
            linux_editor
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn worms_launcher_rejects_editor_decoys() {
        use std::os::unix::fs::symlink;

        let temp_tree = TempTree::new(json!({
            "zed": { "zed-editor": "", "zed": "", "Zed.exe": "" },
            "linux": { "bin": { "ww": "" }, "libexec": {} },
            "target": { "cli": "", "cli.exe": "" },
            "windows": { "Worms": { "bin": { "ww.exe": "" } } },
            "folder": { "worms": {} },
        }));
        let root = temp_tree.path();
        symlink(
            root.join("zed/zed-editor"),
            root.join("linux/libexec/worms-editor"),
        )
        .unwrap();
        symlink(root.join("zed/zed"), root.join("target/worms")).unwrap();
        symlink(root.join("zed/Zed.exe"), root.join("target/worms.exe")).unwrap();
        symlink(
            root.join("zed/Zed.exe"),
            root.join("windows/Worms/Worms.exe"),
        )
        .unwrap();

        for cli_path in ["linux/bin/ww", "target/cli"] {
            assert!(
                locate_worms_editor(
                    &root.join(cli_path),
                    &LINUX_EDITOR_LOCATIONS,
                    &LINUX_EDITOR_NAMES
                )
                .is_err()
            );
        }
        for cli_path in ["windows/Worms/bin/ww.exe", "target/cli.exe"] {
            assert!(
                locate_worms_editor(
                    &root.join(cli_path),
                    &WINDOWS_EDITOR_LOCATIONS,
                    &WINDOWS_EDITOR_NAMES
                )
                .is_err()
            );
        }
        for decoy in [
            "zed/zed-editor",
            "zed/zed",
            "zed/Zed.exe",
            "linux/libexec/worms-editor",
            "target/worms",
            "target/worms.exe",
            "windows/Worms/Worms.exe",
            "folder/worms",
            "missing/worms",
        ] {
            assert!(worms_editor_path(&root.join(decoy), &LINUX_EDITOR_NAMES).is_err());
            assert!(worms_editor_path(&root.join(decoy), &WINDOWS_EDITOR_NAMES).is_err());
        }
    }

    #[test]
    fn worms_launcher_reports_product_version() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn worms_launcher_forwards_worms_urls_but_not_zed_urls() {
        let is_url = |argument: &str| URL_PREFIX.iter().any(|prefix| argument.starts_with(prefix));
        assert!(is_url("worms://settings"));
        assert!(!is_url("zed://settings"));
        assert!(!is_url("zed-cli://server"));
    }
}

fn parse_path_in_wsl(source: &str, wsl: &str) -> Result<String> {
    let mut source = PathWithPosition::parse_str(source);

    let (user, distro_name) = if let Some((user, distro)) = wsl.split_once('@') {
        if user.is_empty() {
            anyhow::bail!("user is empty in wsl argument");
        }
        (Some(user), distro)
    } else {
        (None, wsl)
    };

    let mut args = vec!["--distribution", distro_name];
    if let Some(user) = user {
        args.push("--user");
        args.push(user);
    }

    let command = [
        OsStr::new("realpath"),
        OsStr::new("-s"),
        source.path.as_ref(),
    ];

    let output = util::command::new_std_command("wsl.exe")
        .args(&args)
        .arg("--exec")
        .args(&command)
        .output()?;
    let result = if output.status.success() {
        String::from_utf8_lossy(&output.stdout).to_string()
    } else {
        let fallback = util::command::new_std_command("wsl.exe")
            .args(&args)
            .arg("--")
            .args(&command)
            .output()?;
        String::from_utf8_lossy(&fallback.stdout).to_string()
    };

    source.path = Path::new(result.trim()).to_owned();

    Ok(source.to_string(&|path| path.to_string_lossy().into_owned()))
}

fn main() {
    #[cfg(target_os = "windows")]
    sandbox::run_windows_sandbox_launcher_if_invoked();

    if let Err(error) = run() {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    #[cfg(unix)]
    util::prevent_root_execution();

    // Must happen before clap — SSH invokes cli.exe directly as SSH_ASKPASS
    // and passes the socket path via env var to avoid argument parsing.
    if let Ok(socket) = std::env::var("ZED_ASKPASS_SOCKET") {
        askpass::main_from_args(&socket, std::env::args().skip(1));
        return Ok(());
    }

    let args = Args::parse();

    // `ww --askpass` Makes the launcher operate in nc/netcat mode for use with askpass
    if let Some(socket) = &args.askpass {
        askpass::main(socket);
        return Ok(());
    }

    // Set custom data directory before any path operations
    let user_data_dir = args.user_data_dir.clone();
    if let Some(dir) = &user_data_dir {
        paths::set_custom_data_dir(dir);
    }

    let app = Detect::detect(args.worms.as_deref()).context("Bundle detection")?;

    if let Some(shell) = &args.completions {
        let file_path = std::env::current_exe()?;
        let file_name = file_path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or("--completions expects a UTF-8 name for cli bin")
            .map_err(anyhow::Error::msg)?;
        let mut cmd = Args::command();
        cmd.set_bin_name(file_name);
        cmd.build();
        crate::completions::main(&cmd, shell);
        return Ok(());
    }

    if args.version {
        println!("{}", app.zed_version_string());
        return Ok(());
    }

    if args.system_specs {
        let path = app.path();
        let msg = [
            "The `--system-specs` argument is not supported in the ww launcher, only on the Worms binary.",
            "To retrieve the system specs on the command line, run the following command:",
            &format!("{} --system-specs", path.display()),
        ];
        anyhow::bail!(msg.join("\n"));
    }

    let (server, server_name) =
        IpcOneShotServer::<IpcHandshake>::new().context("Handshake before Worms spawn")?;
    let url = format!("{}{server_name}", cli::CLI_URL_PREFIX);

    let open_behavior = if args.new {
        cli::OpenBehavior::AlwaysNew
    } else if args.add {
        cli::OpenBehavior::Add
    } else if args.existing {
        cli::OpenBehavior::ExistingWindow
    } else if args.classic {
        cli::OpenBehavior::Classic
    } else if args.reuse {
        cli::OpenBehavior::Reuse
    } else {
        cli::OpenBehavior::Default
    };

    let env = {
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            use collections::HashMap;

            // On Linux, the desktop entry uses `cli` to spawn `zed`.
            // We need to handle env vars correctly since std::env::vars() may not contain
            // project-specific vars (e.g. those set by direnv).
            // By setting env to None here, the LSP will use worktree env vars instead,
            // which is what we want.
            if !std::io::stdout().is_terminal() {
                None
            } else {
                Some(std::env::vars().collect::<HashMap<_, _>>())
            }
        }

        #[cfg(target_os = "windows")]
        {
            // On Windows, by default, a child process inherits a copy of the environment block of the parent process.
            // So we don't need to pass env vars explicitly.
            None
        }

        #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "windows")))]
        {
            use collections::HashMap;

            Some(std::env::vars().collect::<HashMap<_, _>>())
        }
    };

    let exit_status = Arc::new(Mutex::new(None));
    let mut paths = vec![];
    let mut urls = vec![];
    let mut diff_paths = vec![];
    let mut stdin_tmp_file: Option<fs::File> = None;
    let mut anonymous_fd_tmp_files = vec![];

    // Check if any diff paths are directories to determine diff_all mode
    let diff_all_mode = args
        .diff
        .chunks(2)
        .any(|pair| Path::new(&pair[0]).is_dir() || Path::new(&pair[1]).is_dir());

    for path in args.diff.chunks(2) {
        let left = parse_path_with_position(&path[0])?;
        let right = parse_path_with_position(&path[1])?;
        for diff_path in [&left, &right] {
            anyhow::ensure!(
                diff_path_exists(diff_path),
                "--diff path does not exist: {diff_path}"
            );
        }
        diff_paths.push([left, right]);
    }

    let (expanded_diff_paths, temp_dirs) = expand_directory_diff_pairs(diff_paths)?;
    diff_paths = expanded_diff_paths;
    // Prevent automatic cleanup of temp directories containing empty stub files
    // for directory diffs. The CLI process may exit before Zed has read these
    // files (e.g., when RPC-ing into an already-running instance). The files
    // live in the OS temp directory and will be cleaned up on reboot.
    for temp_dir in temp_dirs {
        let _ = temp_dir.keep();
    }

    #[cfg(target_os = "windows")]
    let wsl = args.wsl.as_ref();
    #[cfg(not(target_os = "windows"))]
    let wsl = None;

    for path in args.paths_with_position.iter() {
        if URL_PREFIX.iter().any(|&prefix| path.starts_with(prefix)) {
            urls.push(path.to_string());
        } else if path == "-" && args.paths_with_position.len() == 1 {
            let file = NamedTempFile::new()?;
            paths.push(file.path().to_string_lossy().into_owned());
            let (file, _) = file.keep()?;
            stdin_tmp_file = Some(file);
        } else if let Some(file) = anonymous_fd(path) {
            let tmp_file = NamedTempFile::new()?;
            paths.push(tmp_file.path().to_string_lossy().into_owned());
            let (tmp_file, _) = tmp_file.keep()?;
            anonymous_fd_tmp_files.push((file, tmp_file));
        } else if let Some(wsl) = wsl {
            urls.push(format!("file://{}", parse_path_in_wsl(path, wsl)?));
        } else {
            paths.push(parse_path_with_position(path)?);
        }
    }

    anyhow::ensure!(
        args.dev_server_token.is_none(),
        "Dev servers were removed in v0.157.x please upgrade to SSH remoting: https://zed.dev/docs/remote-development"
    );

    rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .stack_size(10 * 1024 * 1024)
        .thread_name(|ix| format!("RayonWorker{}", ix))
        .build_global()
        .unwrap();

    let sender: JoinHandle<anyhow::Result<()>> = thread::Builder::new()
        .name("CliReceiver".to_string())
        .spawn({
            let exit_status = exit_status.clone();
            let user_data_dir_for_thread = user_data_dir.clone();
            move || {
                let (_, handshake) = server.accept().context("Handshake after Worms spawn")?;
                let (tx, rx) = (handshake.requests, handshake.responses);

                #[cfg(target_os = "windows")]
                let wsl = args.wsl;
                #[cfg(not(target_os = "windows"))]
                let wsl = None;

                let open_request = CliRequest::Open {
                    paths,
                    urls,
                    diff_paths,
                    diff_all: diff_all_mode,
                    wsl,
                    wait: args.wait,
                    open_behavior,
                    env,
                    user_data_dir: user_data_dir_for_thread,
                    dev_container: args.dev_container,
                    cwd: env::current_dir().ok(),
                };

                tx.send(if args.debug_state {
                    CliRequest::DebugState
                } else {
                    open_request
                })?;

                while let Ok(response) = rx.recv() {
                    match response {
                        CliResponse::Ping => {}
                        CliResponse::Stdout { message } => println!("{message}"),
                        CliResponse::Stderr { message } => eprintln!("{message}"),
                        CliResponse::Exit { status } => {
                            exit_status.lock().replace(status);
                            return Ok(());
                        }
                        CliResponse::PromptOpenBehavior => {
                            let behavior = prompt_open_behavior()
                                .unwrap_or(cli::CliBehaviorSetting::ExistingWindow);
                            tx.send(CliRequest::SetOpenBehavior { behavior })?;
                        }
                    }
                }

                Ok(())
            }
        })
        .unwrap();

    let stdin_pipe_handle: Option<JoinHandle<anyhow::Result<()>>> =
        stdin_tmp_file.map(|mut tmp_file| {
            thread::Builder::new()
                .name("CliStdin".to_string())
                .spawn(move || {
                    let mut stdin = std::io::stdin().lock();
                    if !io::IsTerminal::is_terminal(&stdin) {
                        io::copy(&mut stdin, &mut tmp_file)?;
                    }
                    Ok(())
                })
                .unwrap()
        });

    let anonymous_fd_pipe_handles: Vec<_> = anonymous_fd_tmp_files
        .into_iter()
        .map(|(mut file, mut tmp_file)| {
            thread::Builder::new()
                .name("CliAnonymousFd".to_string())
                .spawn(move || io::copy(&mut file, &mut tmp_file))
                .unwrap()
        })
        .collect();

    if args.foreground {
        app.run_foreground(url, user_data_dir.as_deref())?;
    } else {
        app.launch(url, user_data_dir.as_deref())?;
        sender.join().unwrap()?;
        if let Some(handle) = stdin_pipe_handle {
            handle.join().unwrap()?;
        }
        for handle in anonymous_fd_pipe_handles {
            handle.join().unwrap()?;
        }
    }

    if let Some(exit_status) = exit_status.lock().take() {
        std::process::exit(exit_status);
    }
    Ok(())
}

fn anonymous_fd(path: &str) -> Option<fs::File> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::{self, FromRawFd};

        let fd_str = path.strip_prefix("/proc/self/fd/")?;

        let link = fs::read_link(path).ok()?;
        if !link.starts_with("memfd:") {
            return None;
        }

        let fd: fd::RawFd = fd_str.parse().ok()?;
        let file = unsafe { fs::File::from_raw_fd(fd) };
        Some(file)
    }
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    {
        use std::os::{
            fd::{self, FromRawFd},
            unix::fs::FileTypeExt,
        };

        let fd_str = path.strip_prefix("/dev/fd/")?;

        let metadata = fs::metadata(path).ok()?;
        let file_type = metadata.file_type();
        if !file_type.is_fifo() && !file_type.is_socket() {
            return None;
        }
        let fd: fd::RawFd = fd_str.parse().ok()?;
        let file = unsafe { fs::File::from_raw_fd(fd) };
        Some(file)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
    {
        _ = path;
        // not implemented for bsd, windows. Could be, but isn't yet
        None
    }
}

/// Shows an interactive prompt asking the user to choose the default open
/// behavior for `ww <path>`. Returns `None` if the prompt cannot be shown
/// (e.g. stdin is not a terminal) or the user cancels.
fn prompt_open_behavior() -> Option<cli::CliBehaviorSetting> {
    if !std::io::stdin().is_terminal() {
        return None;
    }

    let blue = console::Style::new().blue();
    let items = [
        format!(
            "Add to existing Worms window ({})",
            blue.apply_to("ww --existing")
        ),
        format!("Open a new window ({})", blue.apply_to("ww --classic")),
    ];

    let prompt = format!(
        "Configure default behavior for {}\n{}",
        blue.apply_to("ww <path>"),
        console::style("You can change this later in Worms settings"),
    );

    let selection = dialoguer::Select::new()
        .with_prompt(&prompt)
        .items(&items)
        .default(0)
        .interact()
        .ok()?;

    Some(if selection == 0 {
        cli::CliBehaviorSetting::ExistingWindow
    } else {
        cli::CliBehaviorSetting::NewWindow
    })
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux {
    use std::{
        env,
        ffi::OsString,
        io,
        os::unix::net::UnixDatagram,
        path::{Path, PathBuf},
        process::{self, ExitStatus},
    };

    use anyhow::anyhow;
    use cli::FORCE_CLI_MODE_ENV_VAR_NAME;
    use fork::Fork;

    use crate::{Detect, InstalledApp};

    struct App(PathBuf);

    impl Detect {
        pub fn detect(path: Option<&Path>) -> anyhow::Result<impl InstalledApp> {
            let path = if let Some(path) = path {
                crate::worms_editor_path(path, &crate::LINUX_EDITOR_NAMES)?
            } else {
                crate::locate_worms_editor(
                    &env::current_exe()?,
                    &crate::LINUX_EDITOR_LOCATIONS,
                    &crate::LINUX_EDITOR_NAMES,
                )?
            };

            Ok(App(path))
        }
    }

    impl InstalledApp for App {
        fn zed_version_string(&self) -> String {
            format!(
                "Worms {}{} – {}",
                crate::VERSION,
                match option_env!("ZED_COMMIT_SHA") {
                    Some(commit_sha) => format!(" {commit_sha} "),
                    None => "".to_string(),
                },
                self.0.display(),
            )
        }

        fn launch(&self, ipc_url: String, user_data_dir: Option<&str>) -> anyhow::Result<()> {
            let data_dir = user_data_dir
                .map(PathBuf::from)
                .unwrap_or_else(|| paths::data_dir().clone());

            let sock_path = data_dir.join(cli::socket_file_name(
                &release_channel::RELEASE_CHANNEL_NAME,
            ));
            let sock = UnixDatagram::unbound()?;
            if sock.connect(&sock_path).is_err() {
                self.boot_background(ipc_url, user_data_dir)?;
            } else {
                sock.send(ipc_url.as_bytes())?;
            }
            Ok(())
        }

        fn run_foreground(
            &self,
            ipc_url: String,
            user_data_dir: Option<&str>,
        ) -> io::Result<ExitStatus> {
            let mut cmd = std::process::Command::new(self.0.clone());
            cmd.arg(ipc_url);
            if let Some(dir) = user_data_dir {
                cmd.arg("--user-data-dir").arg(dir);
            }
            cmd.status()
        }

        fn path(&self) -> PathBuf {
            self.0.clone()
        }
    }

    impl App {
        fn boot_background(
            &self,
            ipc_url: String,
            user_data_dir: Option<&str>,
        ) -> anyhow::Result<()> {
            let path = &self.0;

            match fork::fork() {
                Ok(Fork::Parent(_)) => Ok(()),
                Ok(Fork::Child) => {
                    unsafe { std::env::set_var(FORCE_CLI_MODE_ENV_VAR_NAME, "") };
                    if fork::setsid().is_err() {
                        eprintln!("failed to setsid: {}", std::io::Error::last_os_error());
                        process::exit(1);
                    }
                    if fork::close_fd().is_err() {
                        eprintln!("failed to close_fd: {}", std::io::Error::last_os_error());
                    }
                    let mut args: Vec<OsString> =
                        vec![path.as_os_str().to_owned(), OsString::from(ipc_url)];
                    if let Some(dir) = user_data_dir {
                        args.push(OsString::from("--user-data-dir"));
                        args.push(OsString::from(dir));
                    }
                    let error = exec::execvp(path.clone(), &args);
                    // if exec succeeded, we never get here.
                    eprintln!("failed to exec {:?}: {}", path, error);
                    process::exit(1)
                }
                Err(_) => Err(anyhow!(io::Error::last_os_error())),
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use release_channel::app_identifier;
    use util::ResultExt as _;
    use windows::{
        Win32::{
            Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GENERIC_WRITE, GetLastError},
            Storage::FileSystem::{
                CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, OPEN_EXISTING, WriteFile,
            },
            System::{Pipes::GetNamedPipeServerProcessId, Threading::CreateMutexW},
            UI::WindowsAndMessaging::AllowSetForegroundWindow,
        },
        core::HSTRING,
    };

    use crate::{Detect, InstalledApp};
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::{ExitStatus, Stdio};

    fn check_single_instance() -> bool {
        let mutex = unsafe {
            CreateMutexW(
                None,
                false,
                &HSTRING::from(format!("{}-Instance-Mutex", app_identifier())),
            )
            .expect("Unable to create instance sync event")
        };
        let last_err = unsafe { GetLastError() };
        let _ = unsafe { CloseHandle(mutex) };
        last_err != ERROR_ALREADY_EXISTS
    }

    struct App(PathBuf);

    impl InstalledApp for App {
        fn zed_version_string(&self) -> String {
            format!(
                "Worms {}{} – {}",
                crate::VERSION,
                match option_env!("ZED_COMMIT_SHA") {
                    Some(commit_sha) => format!(" {commit_sha} "),
                    None => "".to_string(),
                },
                self.0.display(),
            )
        }

        fn launch(&self, ipc_url: String, user_data_dir: Option<&str>) -> anyhow::Result<()> {
            if check_single_instance() {
                let mut cmd = std::process::Command::new(self.0.clone());
                cmd.arg(ipc_url);
                if let Some(dir) = user_data_dir {
                    cmd.arg("--user-data-dir").arg(dir);
                }
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let child = cmd.spawn()?;
                unsafe { AllowSetForegroundWindow(child.id()) }.log_err();
            } else {
                unsafe {
                    let pipe = CreateFileW(
                        &HSTRING::from(format!("\\\\.\\pipe\\{}-Named-Pipe", app_identifier())),
                        GENERIC_WRITE.0,
                        FILE_SHARE_MODE::default(),
                        None,
                        OPEN_EXISTING,
                        FILE_FLAGS_AND_ATTRIBUTES::default(),
                        None,
                    )?;
                    let mut server_process_id = 0;
                    if GetNamedPipeServerProcessId(pipe, &mut server_process_id)
                        .log_err()
                        .is_some()
                    {
                        AllowSetForegroundWindow(server_process_id).log_err();
                    }
                    let message = ipc_url.as_bytes();
                    let mut bytes_written = 0;
                    WriteFile(pipe, Some(message), Some(&mut bytes_written), None)?;
                    CloseHandle(pipe)?;
                }
            }
            Ok(())
        }

        fn run_foreground(
            &self,
            ipc_url: String,
            user_data_dir: Option<&str>,
        ) -> io::Result<ExitStatus> {
            let mut cmd = std::process::Command::new(self.0.clone());
            cmd.arg(ipc_url).arg("--foreground");
            if let Some(dir) = user_data_dir {
                cmd.arg("--user-data-dir").arg(dir);
            }
            cmd.spawn()?.wait()
        }

        fn path(&self) -> PathBuf {
            self.0.clone()
        }
    }

    impl Detect {
        pub fn detect(path: Option<&Path>) -> anyhow::Result<impl InstalledApp> {
            let path = if let Some(path) = path {
                crate::worms_editor_path(path, &crate::WINDOWS_EDITOR_NAMES)?
            } else {
                crate::locate_worms_editor(
                    &std::env::current_exe()?,
                    &crate::WINDOWS_EDITOR_LOCATIONS,
                    &crate::WINDOWS_EDITOR_NAMES,
                )?
            };

            Ok(App(path))
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn worms_launcher_uses_worms_pipe_and_mutex_identity() {
            assert!(release_channel::app_identifier().starts_with("Worms-Editor-"));
        }
    }
}

#[cfg(target_os = "macos")]
mod mac_os {
    use anyhow::{Context as _, Result};
    use core_foundation::{
        array::{CFArray, CFIndex},
        base::TCFType as _,
        string::kCFStringEncodingUTF8,
        url::{CFURL, CFURLCreateWithBytes},
    };
    use core_services::{
        LSLaunchURLSpec, LSOpenFromURLSpec, kLSLaunchDefaults, kLSLaunchDontSwitch,
    };
    use serde::Deserialize;
    use std::{
        ffi::OsStr,
        fs, io,
        path::{Path, PathBuf},
        process::ExitStatus,
        ptr,
    };

    use cli::FORCE_CLI_MODE_ENV_VAR_NAME;

    use crate::{Detect, InstalledApp};

    #[derive(Debug, Deserialize)]
    struct InfoPlist {
        #[serde(rename = "CFBundleExecutable")]
        bundle_executable: String,
        #[serde(rename = "CFBundleShortVersionString")]
        bundle_short_version_string: String,
    }

    enum Bundle {
        App {
            app_bundle: PathBuf,
            plist: InfoPlist,
        },
        LocalPath {
            executable: PathBuf,
        },
    }

    /// Returns the Worms.app containing `cli_path`, or the sibling `worms` binary of a development build.
    fn locate_bundle(cli_path: &Path) -> Result<PathBuf> {
        let mut app_path = cli_path.to_path_buf();
        while app_path.extension() != Some(OsStr::new("app")) {
            if !app_path.pop() {
                return crate::locate_worms_editor(cli_path, &["./worms"], &["worms"])
                    .with_context(|| format!("cannot find Worms.app containing {cli_path:?}"));
            }
        }
        Ok(app_path)
    }

    impl Detect {
        pub fn detect(path: Option<&Path>) -> anyhow::Result<impl InstalledApp> {
            let bundle_path = if let Some(bundle_path) = path {
                bundle_path
                    .canonicalize()
                    .with_context(|| format!("Args bundle path {bundle_path:?} canonicalization"))?
            } else {
                let cli_path = std::env::current_exe()?.canonicalize()?;
                locate_bundle(&cli_path).context("bundle autodiscovery")?
            };

            match bundle_path.extension().and_then(|ext| ext.to_str()) {
                Some("app") => {
                    let plist_path = bundle_path.join("Contents/Info.plist");
                    let plist =
                        plist::from_file::<_, InfoPlist>(&plist_path).with_context(|| {
                            format!("Reading *.app bundle plist file at {plist_path:?}")
                        })?;
                    anyhow::ensure!(
                        plist.bundle_executable == "worms",
                        "{bundle_path:?} is not a Worms app: expected CFBundleExecutable `worms`"
                    );
                    crate::worms_editor_path(&bundle_path.join("Contents/MacOS/worms"), &["worms"])
                        .with_context(|| format!("{bundle_path:?} is not a Worms app"))?;
                    Ok(Bundle::App {
                        app_bundle: bundle_path,
                        plist,
                    })
                }
                _ => Ok(Bundle::LocalPath {
                    executable: crate::worms_editor_path(&bundle_path, &["worms"])?,
                }),
            }
        }
    }

    impl InstalledApp for Bundle {
        fn zed_version_string(&self) -> String {
            format!("Worms {} – {}", self.version(), self.path().display(),)
        }

        fn launch(&self, url: String, user_data_dir: Option<&str>) -> anyhow::Result<()> {
            match self {
                Self::App { app_bundle, .. } => {
                    let app_path = app_bundle;

                    let status = unsafe {
                        let app_url = CFURL::from_path(app_path, true)
                            .with_context(|| format!("invalid app path {app_path:?}"))?;
                        let url_to_open = CFURL::wrap_under_create_rule(CFURLCreateWithBytes(
                            ptr::null(),
                            url.as_ptr(),
                            url.len() as CFIndex,
                            kCFStringEncodingUTF8,
                            ptr::null(),
                        ));
                        // equivalent to: open worms-cli:... -a /Applications/Worms.app
                        let urls_to_open =
                            CFArray::from_copyable(&[url_to_open.as_concrete_TypeRef()]);
                        LSOpenFromURLSpec(
                            &LSLaunchURLSpec {
                                appURL: app_url.as_concrete_TypeRef(),
                                itemURLs: urls_to_open.as_concrete_TypeRef(),
                                passThruParams: ptr::null(),
                                launchFlags: kLSLaunchDefaults | kLSLaunchDontSwitch,
                                asyncRefCon: ptr::null_mut(),
                            },
                            ptr::null_mut(),
                        )
                    };

                    anyhow::ensure!(
                        status == 0,
                        "cannot start app bundle {}",
                        self.zed_version_string()
                    );
                }

                Self::LocalPath { executable, .. } => {
                    let executable_parent = executable
                        .parent()
                        .with_context(|| format!("Executable {executable:?} path has no parent"))?;
                    let subprocess_stdout_file = fs::File::create(
                        executable_parent.join("zed_dev.log"),
                    )
                    .with_context(|| format!("Log file creation in {executable_parent:?}"))?;
                    let subprocess_stdin_file =
                        subprocess_stdout_file.try_clone().with_context(|| {
                            format!("Cloning descriptor for file {subprocess_stdout_file:?}")
                        })?;
                    let mut command = std::process::Command::new(executable);
                    command.env(FORCE_CLI_MODE_ENV_VAR_NAME, "");
                    if let Some(dir) = user_data_dir {
                        command.arg("--user-data-dir").arg(dir);
                    }
                    command
                        .stderr(subprocess_stdout_file)
                        .stdout(subprocess_stdin_file)
                        .arg(url);

                    command
                        .spawn()
                        .with_context(|| format!("Spawning {command:?}"))?;
                }
            }

            Ok(())
        }

        fn run_foreground(
            &self,
            ipc_url: String,
            user_data_dir: Option<&str>,
        ) -> io::Result<ExitStatus> {
            let path = match self {
                Bundle::App { app_bundle, .. } => app_bundle.join("Contents/MacOS/worms"),
                Bundle::LocalPath { executable, .. } => executable.clone(),
            };

            let mut cmd = std::process::Command::new(path);
            cmd.arg(ipc_url);
            if let Some(dir) = user_data_dir {
                cmd.arg("--user-data-dir").arg(dir);
            }
            cmd.status()
        }

        fn path(&self) -> PathBuf {
            match self {
                Bundle::App { app_bundle, .. } => app_bundle.join("Contents/MacOS/worms"),
                Bundle::LocalPath { executable, .. } => executable.clone(),
            }
        }
    }

    impl Bundle {
        fn version(&self) -> String {
            match self {
                Self::App { plist, .. } => plist.bundle_short_version_string.clone(),
                Self::LocalPath { .. } => crate::VERSION.to_string(),
            }
        }

        fn path(&self) -> &Path {
            match self {
                Self::App { app_bundle, .. } => app_bundle,
                Self::LocalPath { executable, .. } => executable,
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;
        use util::test::TempTree;

        fn info_plist(executable: &str) -> String {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleExecutable</key><string>{executable}</string><key>CFBundleShortVersionString</key><string>0.0.1</string></dict></plist>"#
            )
        }

        #[test]
        fn worms_launcher_resolves_bundle_and_dev_sibling() {
            let temp_tree = TempTree::new(json!({
                "Worms Apps": {
                    "Worms.app": {
                        "Contents": {
                            "Info.plist": info_plist("worms"),
                            "MacOS": { "cli": "", "worms": "" },
                        },
                    },
                },
                "target": { "cli": "", "worms": "" },
                "elsewhere": { "cli": "" },
            }));
            let root = temp_tree.path();
            let bundle_path = root.join("Worms Apps").join("Worms.app");

            assert_eq!(
                locate_bundle(&bundle_path.join("Contents/MacOS/cli")).unwrap(),
                bundle_path
            );
            let dev_sibling_path = root.join("target/worms");
            assert_eq!(
                locate_bundle(&root.join("target/cli")).unwrap(),
                dev_sibling_path
            );
            assert!(locate_bundle(&root.join("elsewhere/cli")).is_err());

            let app = Detect::detect(Some(&bundle_path)).unwrap();
            assert_eq!(app.path(), bundle_path.join("Contents/MacOS/worms"));
            assert_eq!(
                app.zed_version_string(),
                format!("Worms 0.0.1 – {}", bundle_path.display())
            );

            let app = Detect::detect(Some(&dev_sibling_path)).unwrap();
            assert_eq!(app.path(), dev_sibling_path);
            assert_eq!(
                app.zed_version_string(),
                format!(
                    "Worms {} – {}",
                    env!("CARGO_PKG_VERSION"),
                    dev_sibling_path.display()
                )
            );
        }

        #[test]
        fn worms_launcher_rejects_zed_decoys() {
            let temp_tree = TempTree::new(json!({
                "Zed.app": {
                    "Contents": {
                        "Info.plist": info_plist("zed"),
                        "MacOS": { "cli": "", "zed": "", "worms": "" },
                    },
                },
                "Renamed.app": {
                    "Contents": {
                        "Info.plist": info_plist("worms"),
                        "MacOS": { "cli": "", "zed": "" },
                    },
                },
                "Linked.app": {
                    "Contents": {
                        "Info.plist": info_plist("worms"),
                        "MacOS": { "cli": "", "zed": "" },
                    },
                },
                "target": { "cli": "", "zed": "" },
                "linked-target": { "cli": "", "zed": "" },
            }));
            let root = temp_tree.path();
            let zed_bundle_path = root.join("Zed.app");
            std::os::unix::fs::symlink(
                root.join("Linked.app/Contents/MacOS/zed"),
                root.join("Linked.app/Contents/MacOS/worms"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                root.join("linked-target/zed"),
                root.join("linked-target/worms"),
            )
            .unwrap();

            assert_eq!(
                locate_bundle(&zed_bundle_path.join("Contents/MacOS/cli")).unwrap(),
                zed_bundle_path
            );
            assert!(Detect::detect(Some(&zed_bundle_path)).is_err());
            assert!(Detect::detect(Some(&root.join("Renamed.app"))).is_err());
            assert!(Detect::detect(Some(&zed_bundle_path.join("Contents/MacOS/zed"))).is_err());
            assert!(Detect::detect(Some(&root.join("target/zed"))).is_err());
            assert!(locate_bundle(&root.join("target/cli")).is_err());
            assert!(Detect::detect(Some(&root.join("Linked.app"))).is_err());
            assert!(locate_bundle(&root.join("linked-target/cli")).is_err());
            assert!(Detect::detect(Some(&root.join("linked-target/worms"))).is_err());
        }
    }
}

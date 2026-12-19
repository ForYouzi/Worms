use anyhow::{Context as _, Result};
use gpui::{AsyncWindowContext, Context, PromptLevel, Window, actions};
use std::env;
use std::ffi::OsStr;
use std::path::Path;
#[cfg(not(target_os = "windows"))]
use std::{io, path::PathBuf};
use workspace::notifications::{DetachAndPromptErr, NotificationId};
use workspace::{Toast, Workspace};

actions!(
    cli,
    [
        /// Installs the `ww` launcher so `ww .` opens folders in Worms from a terminal.
        #[action(name = "InstallWwLauncher", deprecated_aliases = ["cli::InstallCliBinary"])]
        InstallCliBinary,
    ]
);

pub fn install_cli_binary(window: &mut Window, cx: &mut Context<Workspace>) {
    cx.spawn_in(window, async move |workspace, cx| {
        let Some(message) = install_with_retry(cx, install_launcher).await? else {
            return anyhow::Ok(());
        };
        workspace.update_in(cx, |workspace, _, cx| {
            struct InstalledWwLauncher;

            workspace.show_toast(
                Toast::new(NotificationId::unique::<InstalledWwLauncher>(), message),
                cx,
            )
        })?;
        anyhow::Ok(())
    })
    .detach_and_prompt_err("Cannot install `ww`", window, cx, |_, _, _| None);
}

/// Runs `install` until it succeeds, offering Retry or Cancel after each failure.
/// Returns `None` if the user cancels.
async fn install_with_retry(
    cx: &mut AsyncWindowContext,
    mut install: impl AsyncFnMut(&mut AsyncWindowContext) -> Result<String>,
) -> Result<Option<String>> {
    loop {
        let error = match install(cx).await {
            Ok(message) => return Ok(Some(message)),
            Err(error) => error,
        };
        log::error!("failed to install the ww launcher: {error:#}");
        let detail = format!("{error:#}");
        let answer = cx
            .prompt(
                PromptLevel::Critical,
                "Couldn't install `ww`",
                Some(&detail),
                &["Retry", "Cancel"],
            )
            .await?;
        if answer != 0 {
            return Ok(None);
        }
    }
}

#[cfg(not(target_os = "windows"))]
async fn install_launcher(cx: &mut AsyncWindowContext) -> Result<String> {
    let (launcher_path, link_path) = launcher_and_link_paths(cx)?;
    link_launcher(&launcher_path, &link_path)
        .map_err(|error| link_error(error, &launcher_path, &link_path))?;
    Ok(installed_message(
        &link_path,
        env::var_os("PATH").as_deref(),
    ))
}

/// Windows packages ship the launcher as `bin\ww.exe` next to `Worms.exe`, so there is nothing to link.
#[cfg(target_os = "windows")]
async fn install_launcher(_: &mut AsyncWindowContext) -> Result<String> {
    let editor_path = env::current_exe().context("locating Worms.exe")?;
    let launcher_path = editor_path
        .parent()
        .with_context(|| format!("{} has no parent directory", editor_path.display()))?
        .join("bin")
        .join("ww.exe");
    anyhow::ensure!(
        launcher_path.is_file(),
        "The `ww` launcher was not found at {}. Reinstall Worms, then choose Retry.",
        launcher_path.display()
    );
    Ok(installed_message(
        &launcher_path,
        env::var_os("PATH").as_deref(),
    ))
}

#[cfg(target_os = "macos")]
fn launcher_and_link_paths(cx: &mut AsyncWindowContext) -> Result<(PathBuf, PathBuf)> {
    let launcher_path = cx
        .update(|_, cx| cx.path_for_auxiliary_executable("cli"))?
        .context("locating the `ww` launcher inside Worms.app")?;
    Ok((launcher_path, PathBuf::from("/usr/local/bin/ww")))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn launcher_and_link_paths(_: &mut AsyncWindowContext) -> Result<(PathBuf, PathBuf)> {
    let editor_path = env::current_exe().context("locating the Worms editor")?;
    // Packages ship the editor as `libexec/worms-editor` and the launcher as `bin/ww`.
    let launcher_path = editor_path
        .parent()
        .and_then(Path::parent)
        .with_context(|| format!("{} has no package directory", editor_path.display()))?
        .join("bin")
        .join("ww");
    anyhow::ensure!(
        launcher_path.is_file(),
        "The `ww` launcher was not found at {}. Reinstall Worms, then choose Retry.",
        launcher_path.display()
    );
    Ok((launcher_path, util::paths::home_dir().join(".local/bin/ww")))
}

/// Creates `link_path` as a symlink to `launcher_path`, or does nothing if it already is one.
///
/// A missing launcher is `NotFound` and a non-file launcher is `InvalidInput`, so no
/// dangling link is created. Anything else at `link_path`, including a dangling
/// symlink, is reported as `AlreadyExists` and left untouched.
#[cfg(not(target_os = "windows"))]
fn link_launcher(launcher_path: &Path, link_path: &Path) -> io::Result<()> {
    if !std::fs::metadata(launcher_path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if let Some(link_directory) = link_path.parent() {
        std::fs::create_dir_all(link_directory)?;
    }
    // symlink(2) never replaces an existing entry, so checking afterwards cannot race.
    match std::os::unix::fs::symlink(launcher_path, link_path) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if std::fs::read_link(link_path).is_ok_and(|target| target == launcher_path) {
                Ok(())
            } else {
                Err(error)
            }
        }
        result => result,
    }
}

#[cfg(not(target_os = "windows"))]
fn link_error(error: io::Error, launcher_path: &Path, link_path: &Path) -> anyhow::Error {
    let guidance = match error.kind() {
        io::ErrorKind::AlreadyExists => format!(
            "{} already exists and is not a link to {}. Worms will not replace it. Move or remove it, then choose Retry.",
            link_path.display(),
            launcher_path.display()
        ),
        io::ErrorKind::NotFound | io::ErrorKind::InvalidInput => format!(
            "The `ww` launcher at {} is missing or is not a file. Reinstall Worms, then choose Retry.",
            launcher_path.display()
        ),
        io::ErrorKind::PermissionDenied => {
            // Name the nearest existing folder, since the link's own folder may not exist yet.
            let blocked_directory = link_path
                .ancestors()
                .skip(1)
                .find(|directory| directory.exists())
                .unwrap_or(link_path);
            format!(
                "Permission denied while creating {}. Worms does not use administrator access. Make {} writable for your user, then choose Retry. Or link `ww` to {} from a folder you own that is on your PATH, such as ~/.local/bin.",
                link_path.display(),
                blocked_directory.display(),
                launcher_path.display()
            )
        }
        _ => format!(
            "Couldn't link {} to {}.",
            link_path.display(),
            launcher_path.display()
        ),
    };
    anyhow::Error::new(error).context(guidance)
}

fn installed_message(launcher_path: &Path, path_variable: Option<&OsStr>) -> String {
    let mut message = format!(
        "`ww` is ready at {}. Run `ww .` in a terminal to open the current folder in Worms.",
        launcher_path.display()
    );
    if let Some(launcher_directory) = launcher_path.parent()
        && !path_contains_directory(path_variable, launcher_directory)
    {
        message.push_str(&format!(
            " Add {} to your PATH so your shell can find `ww`.",
            launcher_directory.display()
        ));
    }
    message
}

fn path_contains_directory(path_variable: Option<&OsStr>, directory: &Path) -> bool {
    path_variable.is_some_and(|paths| env::split_paths(paths).any(|path| path == directory))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::cell::Cell;
    use std::fs;
    use std::rc::Rc;

    #[gpui::test]
    async fn worms_install_prompt_retries_until_success(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let attempts = Rc::new(Cell::new(0));
        let task = cx.update(|window, cx| {
            let attempts = attempts.clone();
            window.spawn(cx, async move |cx| {
                install_with_retry(cx, async |_: &mut AsyncWindowContext| -> Result<String> {
                    attempts.set(attempts.get() + 1);
                    anyhow::ensure!(attempts.get() > 1, "Permission denied");
                    Ok("ready".to_string())
                })
                .await
            })
        });

        cx.run_until_parked();
        assert_eq!(attempts.get(), 1);
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Retry");
        cx.run_until_parked();

        assert_eq!(attempts.get(), 2);
        assert!(!cx.has_pending_prompt());
        assert_eq!(task.await.ok().flatten().as_deref(), Some("ready"));
    }

    #[gpui::test]
    async fn worms_install_prompt_cancel_stops_retrying(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let attempts = Rc::new(Cell::new(0));
        let task = cx.update(|window, cx| {
            let attempts = attempts.clone();
            window.spawn(cx, async move |cx| {
                install_with_retry(cx, async |_: &mut AsyncWindowContext| -> Result<String> {
                    attempts.set(attempts.get() + 1);
                    anyhow::bail!("Permission denied")
                })
                .await
            })
        });

        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();

        assert_eq!(attempts.get(), 1);
        assert!(!cx.has_pending_prompt());
        assert!(matches!(task.await, Ok(None)));
    }

    #[test]
    fn worms_install_message_checks_path() -> Result<()> {
        let launcher_directory = Path::new("/opt/worms apps/bin");
        let launcher_path = launcher_directory.join("ww");
        let path_variable = env::join_paths([Path::new("/usr/bin"), launcher_directory])?;

        assert!(path_contains_directory(
            Some(&path_variable),
            launcher_directory
        ));
        assert!(!path_contains_directory(
            Some(OsStr::new("/usr/bin")),
            launcher_directory
        ));
        assert!(!path_contains_directory(None, launcher_directory));

        let on_path = installed_message(&launcher_path, Some(&path_variable));
        assert!(on_path.contains("`ww .`"));
        assert!(!on_path.contains("PATH"));

        let off_path = installed_message(&launcher_path, Some(OsStr::new("/usr/bin")));
        assert!(off_path.contains("Add /opt/worms apps/bin to your PATH"));
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn worms_install_creates_link_in_missing_directory_and_repeats() -> Result<()> {
        let root = tempfile::tempdir()?;
        let launcher_path = root.path().join("Worms Apps/Worms.app/Contents/MacOS/cli");
        fs::create_dir_all(launcher_path.parent().context("launcher directory")?)?;
        fs::write(&launcher_path, "")?;
        let link_path = root.path().join("missing/bin/ww");

        link_launcher(&launcher_path, &link_path)?;
        assert_eq!(fs::read_link(&link_path)?, launcher_path);

        link_launcher(&launcher_path, &link_path)?;
        assert_eq!(fs::read_link(&link_path)?, launcher_path);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn worms_install_rejects_missing_or_non_file_launcher() -> Result<()> {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir()?;
        let missing_launcher = root.path().join("missing/cli");
        let directory_launcher = root.path().join("directory-cli");
        fs::create_dir(&directory_launcher)?;

        let link_path = root.path().join("new-bin/ww");
        assert_eq!(
            link_launcher(&missing_launcher, &link_path).map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
        assert_eq!(
            link_launcher(&directory_launcher, &link_path).map_err(|error| error.kind()),
            Err(io::ErrorKind::InvalidInput)
        );
        assert!(fs::symlink_metadata(root.path().join("new-bin")).is_err());

        let foreign_target = root.path().join("other-ww");
        fs::write(&foreign_target, "")?;
        let foreign_link = root.path().join("ww-foreign");
        symlink(&foreign_target, &foreign_link)?;
        let dangling_target = root.path().join("missing-ww");
        let dangling_link = root.path().join("ww-dangling");
        symlink(&dangling_target, &dangling_link)?;
        for link_path in [&foreign_link, &dangling_link] {
            assert_eq!(
                link_launcher(&missing_launcher, link_path).map_err(|error| error.kind()),
                Err(io::ErrorKind::NotFound)
            );
        }
        assert_eq!(fs::read_link(&foreign_link)?, foreign_target);
        assert_eq!(fs::read_link(&dangling_link)?, dangling_target);

        let message = format!(
            "{:#}",
            link_error(
                io::ErrorKind::NotFound.into(),
                &missing_launcher,
                &link_path
            )
        );
        assert!(message.contains("missing or is not a file"));
        assert!(message.contains("Retry"));
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn worms_install_never_replaces_conflicts() -> Result<()> {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir()?;
        let launcher_path = root.path().join("cli");
        fs::write(&launcher_path, "")?;

        let file_path = root.path().join("ww-file");
        fs::write(&file_path, "user file")?;
        assert_eq!(
            link_launcher(&launcher_path, &file_path).map_err(|error| error.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_to_string(&file_path)?, "user file");

        let foreign_target = root.path().join("other-ww");
        fs::write(&foreign_target, "")?;
        let foreign_link = root.path().join("ww-foreign");
        symlink(&foreign_target, &foreign_link)?;
        assert_eq!(
            link_launcher(&launcher_path, &foreign_link).map_err(|error| error.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_link(&foreign_link)?, foreign_target);

        let dangling_target = root.path().join("missing-ww");
        let dangling_link = root.path().join("ww-dangling");
        symlink(&dangling_target, &dangling_link)?;
        assert_eq!(
            link_launcher(&launcher_path, &dangling_link).map_err(|error| error.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_link(&dangling_link)?, dangling_target);

        let message = format!(
            "{:#}",
            link_error(
                io::ErrorKind::AlreadyExists.into(),
                &launcher_path,
                &dangling_link
            )
        );
        assert!(message.contains("will not replace it"));
        assert!(message.contains("Retry"));
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn worms_install_reports_permission_denied() -> Result<()> {
        use std::os::unix::fs::PermissionsExt as _;

        let root = tempfile::tempdir()?;
        let launcher_path = root.path().join("cli");
        fs::write(&launcher_path, "")?;
        let locked_directory = root.path().join("locked");
        fs::create_dir(&locked_directory)?;
        fs::set_permissions(&locked_directory, fs::Permissions::from_mode(0o555))?;

        let direct_link = locked_directory.join("ww");
        let missing_directory_link = locked_directory.join("bin/ww");
        let direct_result =
            link_launcher(&launcher_path, &direct_link).map_err(|error| error.kind());
        let missing_directory_result =
            link_launcher(&launcher_path, &missing_directory_link).map_err(|error| error.kind());
        fs::set_permissions(&locked_directory, fs::Permissions::from_mode(0o755))?;

        assert_eq!(direct_result, Err(io::ErrorKind::PermissionDenied));
        assert_eq!(
            missing_directory_result,
            Err(io::ErrorKind::PermissionDenied)
        );
        assert!(fs::read_dir(&locked_directory)?.next().is_none());

        for link_path in [&direct_link, &missing_directory_link] {
            let message = format!(
                "{:#}",
                link_error(
                    io::ErrorKind::PermissionDenied.into(),
                    &launcher_path,
                    link_path
                )
            );
            assert!(message.contains("Permission denied"));
            assert!(message.contains("does not use administrator access"));
            assert!(message.contains(&format!(
                "Make {} writable for your user",
                locked_directory.display()
            )));
            assert!(message.contains("a folder you own that is on your PATH"));
            assert!(message.contains("Retry"));
            assert!(!message.contains("sudo"));
        }
        Ok(())
    }
}

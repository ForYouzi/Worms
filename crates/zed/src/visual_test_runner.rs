// Allow blocking process commands in this binary - it's a synchronous test runner
#![allow(clippy::disallowed_methods)]

//! Visual Test Runner
//!
//! This binary runs visual regression tests for Zed's UI. It captures screenshots
//! of real Zed windows and compares them against baseline images.
//!
//! **Note: This tool is macOS-only** because it uses `VisualTestAppContext` which
//! depends on the macOS Metal renderer for accurate screenshot capture.
//!
//! ## How It Works
//!
//! This tool uses `VisualTestAppContext` which combines:
//! - Real Metal/compositor rendering for accurate screenshots
//! - Deterministic task scheduling via TestDispatcher
//! - Controllable time via `advance_clock` for testing time-based behaviors
//!
//! This approach:
//! - Does NOT require Screen Recording permission
//! - Does NOT require the window to be visible on screen
//! - Captures raw GPUI output without system window chrome
//! - Is fully deterministic - tooltips, animations, etc. work reliably
//!
//! ## Usage
//!
//! Run the visual tests:
//!   cargo run -p zed --bin zed-visual-test-runner --features visual-tests
//!
//! Update baseline images (when UI intentionally changes):
//!   UPDATE_BASELINE=1 cargo run -p zed --bin zed-visual-test-runner --features visual-tests
//!
//! Capture the README editor scenes (Apollo Dark and Apollo Light, 1440/768/375
//! wide, 100% and 200% zoom):
//!   WORMS_CAPTURE_DIR="$TMPDIR/worms-captures" cargo run -p zed --bin zed-visual-test-runner --features visual-tests
//!
//! ## Environment Variables
//!
//!   UPDATE_BASELINE - Set to update baseline images instead of comparing
//!   VISUAL_TEST_OUTPUT_DIR - Directory to save test output (default: target/visual_tests)
//!   WORMS_CAPTURE_DIR - Absolute directory for README editor scenes (skipped when unset)

// Stub main for non-macOS platforms
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Visual test runner is only supported on macOS");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
fn main() {
    // Set ZED_STATELESS early to prevent file system access to real config directories
    // This must be done before any code accesses zed_env_vars::ZED_STATELESS
    // SAFETY: We're at the start of main(), before any threads are spawned
    unsafe {
        std::env::set_var("ZED_STATELESS", "1");
    }

    env_logger::builder()
        .filter_level(log::LevelFilter::Info)
        .init();

    let update_baseline = std::env::var("UPDATE_BASELINE").is_ok();

    // Create a temporary directory for test files
    // Canonicalize the path to resolve symlinks (on macOS, /var -> /private/var)
    // which prevents "path does not exist" errors during worktree scanning
    // Use keep() to prevent auto-cleanup - background worktree tasks may still be running
    // when tests complete, so we let the OS clean up temp directories on process exit
    let temp_dir = tempfile::tempdir().expect("Failed to create temp directory");
    let temp_path = temp_dir.keep();
    let canonical_temp = temp_path
        .canonicalize()
        .expect("Failed to canonicalize temp directory");
    let project_path = canonical_temp.join("project");
    std::fs::create_dir_all(&project_path).expect("Failed to create project directory");

    // Create test files in the real filesystem
    create_test_files(&project_path);

    let test_result = std::panic::catch_unwind(|| run_visual_tests(project_path, update_baseline));

    // Note: We don't delete temp_path here because background worktree tasks may still
    // be running. The directory will be cleaned up when the process exits or by the OS.

    match test_result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            eprintln!("Visual tests failed: {}", e);
            std::process::exit(1);
        }
        Err(_) => {
            eprintln!("Visual tests panicked");
            std::process::exit(1);
        }
    }
}

// All macOS-specific imports grouped together
#[cfg(target_os = "macos")]
mod screenshot;

#[cfg(target_os = "macos")]
use {
    anyhow::{Context as _, Result},
    assets::Assets,
    editor::{Editor, display_map::DisplayRow},
    feature_flags::FeatureFlagAppExt as _,
    futures::FutureExt as _,
    git_ui::project_diff::ProjectDiff,
    gpui::{
        App, AppContext as _, Bounds, Entity, Focusable as _, KeyBinding, Modifiers, Render,
        UpdateGlobal as _, VisualTestAppContext, WindowBounds, WindowHandle, WindowOptions, point,
        px, size,
    },
    image::RgbaImage,
    project::Project,
    project_panel::ProjectPanel,
    settings::{Settings as _, SettingsStore},
    std::{
        ffi::OsString,
        path::{Path, PathBuf},
        sync::Arc,
        time::Duration,
    },
    theme::ActiveTheme as _,
    theme_settings::ThemeSettings,
    util::ResultExt as _,
    workspace::{AppState, Workspace},
};

#[cfg(target_os = "macos")]
fn open_visual_window<V: Render + 'static>(
    cx: &mut VisualTestAppContext,
    options: WindowOptions,
    build_root_view: impl FnOnce(&mut gpui::Window, &mut App) -> Entity<V> + 'static,
) -> Result<WindowHandle<V>> {
    let task = cx.update(|cx| cx.open_window(options, build_root_view));
    cx.run_until_parked();
    task.now_or_never()
        .context("Window creation did not complete")?
}

// All macOS-specific constants grouped together
#[cfg(target_os = "macos")]
mod constants {
    use std::time::Duration;

    /// Baseline images are stored relative to this file
    pub const BASELINE_DIR: &str = "crates/zed/test_fixtures/visual_tests";

    /// Threshold for image comparison (0.0 to 1.0)
    /// Images must match at least this percentage to pass
    pub const MATCH_THRESHOLD: f64 = 0.99;

    /// Tooltip show delay - must match TOOLTIP_SHOW_DELAY in gpui/src/elements/div.rs
    pub const TOOLTIP_SHOW_DELAY: Duration = Duration::from_millis(500);
}

#[cfg(target_os = "macos")]
use constants::*;

#[cfg(target_os = "macos")]
fn run_visual_tests(project_path: PathBuf, update_baseline: bool) -> Result<()> {
    // Create the visual test context with deterministic task scheduling
    // Use real Assets so that SVG icons render properly
    let mut cx = VisualTestAppContext::with_asset_source(
        gpui_platform::current_platform(false),
        Arc::new(Assets),
    );

    // Use the same embedded fonts as the desktop app.
    cx.update(|cx| {
        Assets.load_fonts(cx).unwrap();
    });

    // Initialize settings store with real default settings (not test settings)
    // Test settings use Courier font, but we want the real Zed fonts for visual tests
    cx.update(|cx| {
        settings::init(cx);
    });

    // Create AppState using the test initialization
    let app_state = cx.update(|cx| init_app_state(cx));

    // Set the global app state so settings_ui and other subsystems can find it
    cx.update(|cx| {
        AppState::set_global(app_state.clone(), cx);
    });

    // Initialize all Zed subsystems
    cx.update(|cx| {
        gpui_tokio::init(cx);
        theme_settings::init(theme::LoadThemes::All(Box::new(Assets)), cx);
        workspace::init(app_state.clone(), cx);
        release_channel::init(semver::Version::new(0, 0, 0), cx);
        command_palette::init(cx);
        tab_switcher::init(cx);
        editor::init(cx);
        vim::init(cx);
        title_bar::init(cx);
        project_panel::init(cx);
        outline_panel::init(cx);
        terminal_view::init(cx);
        image_viewer::init(cx);
        search::init(cx);
        lsp_locations::init(cx);
        cx.set_global(workspace::PaneSearchBarCallbacks {
            setup_search_bar: |languages, toolbar, window, cx| {
                let search_bar = cx.new(|cx| search::BufferSearchBar::new(languages, window, cx));
                toolbar.update(cx, |toolbar, cx| {
                    toolbar.add_item(search_bar, window, cx);
                });
            },
            wrap_div_with_search_actions: search::buffer_search::register_pane_search_actions,
        });
        languages::init(
            app_state.languages.clone(),
            app_state.fs.clone(),
            app_state.managed_resources.clone(),
            cx,
        );
        git_ui::init(cx);
        settings_ui::init(cx);

        // Load default keymaps so tooltips can show keybindings like "f9" for ToggleBreakpoint
        // We load a minimal set of editor keybindings needed for visual tests
        cx.bind_keys([KeyBinding::new(
            "f9",
            editor::actions::ToggleBreakpoint,
            Some("Editor"),
        )]);
    });

    // Grammars give sample files real highlighting, but a language server would
    // make captures depend on whatever toolchain the host has installed.
    apply_user_settings(BASE_USER_SETTINGS, &mut cx)?;

    // Run until all initialization tasks complete
    cx.run_until_parked();

    if let Some(value) = std::env::var_os(CAPTURE_DIR_ENV) {
        let output_dir = capture_dir_from(value)?;
        let captures = run_readme_editor_scenes(&app_state, &output_dir, &mut cx)?;
        println!("Captured {} native editor scenes", captures.len());
        return Ok(());
    }

    // Open workspace window
    let window_size = size(px(1280.0), px(800.0));
    let bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: window_size,
    };

    // Create a project for the workspace
    let project = cx.update(|cx| {
        project::Project::local(
            app_state.client.clone(),
            app_state.managed_resources.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags {
                init_worktree_trust: false,
                ..Default::default()
            },
            cx,
        )
    });

    let project_for_window = project;
    let app_state_for_window = app_state.clone();
    let workspace_window: WindowHandle<Workspace> = open_visual_window(
        &mut cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| Workspace::new(None, project_for_window, app_state_for_window, window, cx))
        },
    )
    .context("Failed to open workspace window")?;

    cx.run_until_parked();

    // Add the test project as a worktree
    let add_worktree_task = workspace_window
        .update(&mut cx, |workspace, _window, cx| {
            let project = workspace.project().clone();
            project.update(cx, |project, cx| {
                project.find_or_create_worktree(&project_path, true, cx)
            })
        })
        .context("Failed to start adding worktree")?;

    // Use block_test to wait for the worktree task
    // block_test runs both foreground and background tasks, which is needed because
    // worktree creation spawns foreground tasks via cx.spawn
    // Allow parking since filesystem operations happen outside the test dispatcher
    cx.background_executor.allow_parking();
    let worktree_result = cx.foreground_executor.block_test(add_worktree_task);
    cx.background_executor.forbid_parking();
    worktree_result.context("Failed to add worktree")?;

    cx.run_until_parked();

    // Create and add the project panel
    let (weak_workspace, async_window_cx) = workspace_window
        .update(&mut cx, |workspace, window, cx| {
            (workspace.weak_handle(), window.to_async(cx))
        })
        .context("Failed to get workspace handle")?;

    cx.background_executor.allow_parking();
    let panel = cx
        .foreground_executor
        .block_test(ProjectPanel::load(weak_workspace, async_window_cx))
        .context("Failed to load project panel")?;
    cx.background_executor.forbid_parking();

    workspace_window
        .update(&mut cx, |workspace, window, cx| {
            workspace.add_panel(panel, window, cx);
        })
        .log_err();

    cx.run_until_parked();

    // Open the project panel
    workspace_window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_panel::<ProjectPanel>(window, cx);
        })
        .log_err();

    cx.run_until_parked();

    // Open main.rs in the editor
    let open_file_task = workspace_window
        .update(&mut cx, |workspace, window, cx| {
            let worktree = workspace.project().read(cx).worktrees(cx).next();
            if let Some(worktree) = worktree {
                let worktree_id = worktree.read(cx).id();
                let rel_path: std::sync::Arc<util::rel_path::RelPath> =
                    util::rel_path::rel_path("src/main.rs").into();
                let project_path: project::ProjectPath = (worktree_id, rel_path).into();
                Some(workspace.open_path(project_path, None, true, window, cx))
            } else {
                None
            }
        })
        .log_err()
        .flatten();

    if let Some(task) = open_file_task {
        cx.background_executor.allow_parking();
        let block_result = cx.foreground_executor.block_test(task);
        cx.background_executor.forbid_parking();
        if let Ok(item) = block_result {
            workspace_window
                .update(&mut cx, |workspace, window, cx| {
                    let pane = workspace.active_pane().clone();
                    pane.update(cx, |pane, cx| {
                        if let Some(index) = pane.index_for_item(item.as_ref()) {
                            pane.activate_item(index, true, true, window, cx);
                        }
                    });
                })
                .log_err();
        }
    }

    cx.run_until_parked();

    // Request a window refresh
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })
    .log_err();

    cx.run_until_parked();

    // Track test results
    let mut passed = 0;
    let mut failed = 0;
    let mut updated = 0;

    // Run Test 1: Project Panel (with project panel visible)
    println!("\n--- Test 1: project_panel ---");
    match run_visual_test(
        "project_panel",
        workspace_window.into(),
        &mut cx,
        update_baseline,
    ) {
        Ok(TestResult::Passed) => {
            println!("✓ project_panel: PASSED");
            passed += 1;
        }
        Ok(TestResult::BaselineUpdated(_)) => {
            println!("✓ project_panel: Baseline updated");
            updated += 1;
        }
        Err(e) => {
            eprintln!("✗ project_panel: FAILED - {}", e);
            failed += 1;
        }
    }

    // Run Test 2: Workspace with Editor
    println!("\n--- Test 2: workspace_with_editor ---");

    // Close project panel for this test
    workspace_window
        .update(&mut cx, |workspace, window, cx| {
            workspace.close_panel::<ProjectPanel>(window, cx);
        })
        .log_err();

    cx.run_until_parked();

    match run_visual_test(
        "workspace_with_editor",
        workspace_window.into(),
        &mut cx,
        update_baseline,
    ) {
        Ok(TestResult::Passed) => {
            println!("✓ workspace_with_editor: PASSED");
            passed += 1;
        }
        Ok(TestResult::BaselineUpdated(_)) => {
            println!("✓ workspace_with_editor: Baseline updated");
            updated += 1;
        }
        Err(e) => {
            eprintln!("✗ workspace_with_editor: FAILED - {}", e);
            failed += 1;
        }
    }

    // Run Test 3: Error wrapping visual tests
    println!("\n--- Test 3: error_message_wrapping ---");
    match run_error_wrapping_visual_tests(app_state.clone(), &mut cx, update_baseline) {
        Ok(TestResult::Passed) => {
            println!("✓ error_message_wrapping: PASSED");
            passed += 1;
        }
        Ok(TestResult::BaselineUpdated(_)) => {
            println!("✓ error_message_wrapping: Baselines updated");
            updated += 1;
        }
        Err(e) => {
            eprintln!("✗ error_message_wrapping: FAILED - {}", e);
            failed += 1;
        }
    }

    // Run Test 4: Breakpoint Hover visual tests
    println!("\n--- Test 4: breakpoint_hover (3 variants) ---");
    match run_breakpoint_hover_visual_tests(app_state.clone(), &mut cx, update_baseline) {
        Ok(TestResult::Passed) => {
            println!("✓ breakpoint_hover: PASSED");
            passed += 1;
        }
        Ok(TestResult::BaselineUpdated(_)) => {
            println!("✓ breakpoint_hover: Baselines updated");
            updated += 1;
        }
        Err(e) => {
            eprintln!("✗ breakpoint_hover: FAILED - {}", e);
            failed += 1;
        }
    }

    // Run Test 5: Diff Review Button visual tests
    println!("\n--- Test 5: diff_review_button (3 variants) ---");
    match run_diff_review_visual_tests(app_state.clone(), &mut cx, update_baseline) {
        Ok(TestResult::Passed) => {
            println!("✓ diff_review_button: PASSED");
            passed += 1;
        }
        Ok(TestResult::BaselineUpdated(_)) => {
            println!("✓ diff_review_button: Baselines updated");
            updated += 1;
        }
        Err(e) => {
            eprintln!("✗ diff_review_button: FAILED - {}", e);
            failed += 1;
        }
    }

    // Clean up the main workspace's worktree to stop background scanning tasks
    // This prevents "root path could not be canonicalized" errors when main() drops temp_dir
    workspace_window
        .update(&mut cx, |workspace, _window, cx| {
            let project = workspace.project().clone();
            project.update(cx, |project, cx| {
                let worktree_ids: Vec<_> =
                    project.worktrees(cx).map(|wt| wt.read(cx).id()).collect();
                for id in worktree_ids {
                    project.remove_worktree(id, cx);
                }
            });
        })
        .log_err();

    cx.run_until_parked();

    // Close the main window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();

    // Run until all cleanup tasks complete
    cx.run_until_parked();

    // Give background tasks time to finish, including scrollbar hide timers (1 second)
    for _ in 0..15 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Print summary
    println!("\n=== Test Summary ===");
    println!("Passed: {}", passed);
    println!("Failed: {}", failed);
    if updated > 0 {
        println!("Baselines Updated: {}", updated);
    }

    if failed > 0 {
        eprintln!("\n=== Visual Tests FAILED ===");
        Err(anyhow::anyhow!("{} tests failed", failed))
    } else {
        println!("\n=== All Visual Tests PASSED ===");
        Ok(())
    }
}

#[cfg(target_os = "macos")]
enum TestResult {
    Passed,
    BaselineUpdated(PathBuf),
}

#[cfg(target_os = "macos")]
fn run_visual_test(
    test_name: &str,
    window: gpui::AnyWindowHandle,
    cx: &mut VisualTestAppContext,
    update_baseline: bool,
) -> Result<TestResult> {
    // Ensure all pending work is done
    cx.run_until_parked();

    // Refresh the window to ensure it's fully rendered
    cx.update_window(window, |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture the screenshot using direct texture capture
    let screenshot = screenshot::capture(window, cx)?;

    // Get paths
    let baseline_path = get_baseline_path(test_name);
    let output_dir = std::env::var("VISUAL_TEST_OUTPUT_DIR")
        .unwrap_or_else(|_| "target/visual_tests".to_string());
    let output_path = PathBuf::from(&output_dir).join(format!("{}.png", test_name));

    // Ensure output directory exists
    std::fs::create_dir_all(&output_dir)?;

    // Always save the current screenshot
    screenshot.save(&output_path)?;
    println!("  Screenshot saved to: {}", output_path.display());

    if update_baseline {
        // Update the baseline
        if let Some(parent) = baseline_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        screenshot.save(&baseline_path)?;
        println!("  Baseline updated: {}", baseline_path.display());
        return Ok(TestResult::BaselineUpdated(baseline_path));
    }

    // Compare with baseline
    if !baseline_path.exists() {
        return Err(anyhow::anyhow!(
            "Baseline not found: {}. Run with UPDATE_BASELINE=1 to create it.",
            baseline_path.display()
        ));
    }

    let baseline = image::open(&baseline_path)?.to_rgba8();
    let comparison = compare_images(&screenshot, &baseline);

    println!(
        "  Match: {:.2}% ({} different pixels)",
        comparison.match_percentage * 100.0,
        comparison.diff_pixel_count
    );

    if comparison.match_percentage >= MATCH_THRESHOLD {
        Ok(TestResult::Passed)
    } else {
        // Save diff image
        let diff_path = PathBuf::from(&output_dir).join(format!("{}_diff.png", test_name));
        comparison.diff_image.save(&diff_path)?;
        println!("  Diff image saved to: {}", diff_path.display());

        Err(anyhow::anyhow!(
            "Image mismatch: {:.2}% match (threshold: {:.2}%)",
            comparison.match_percentage * 100.0,
            MATCH_THRESHOLD * 100.0
        ))
    }
}

#[cfg(target_os = "macos")]
fn get_baseline_path(test_name: &str) -> PathBuf {
    // Get the workspace root (where Cargo.toml is)
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
    let workspace_root = PathBuf::from(manifest_dir)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    workspace_root
        .join(BASELINE_DIR)
        .join(format!("{}.png", test_name))
}

#[cfg(target_os = "macos")]
struct ImageComparison {
    match_percentage: f64,
    diff_image: RgbaImage,
    diff_pixel_count: u32,
    #[allow(dead_code)]
    total_pixels: u32,
}

#[cfg(target_os = "macos")]
fn compare_images(actual: &RgbaImage, expected: &RgbaImage) -> ImageComparison {
    let width = actual.width().max(expected.width());
    let height = actual.height().max(expected.height());
    let total_pixels = width * height;

    let mut diff_image = RgbaImage::new(width, height);
    let mut matching_pixels = 0u32;

    for y in 0..height {
        for x in 0..width {
            let actual_pixel = if x < actual.width() && y < actual.height() {
                *actual.get_pixel(x, y)
            } else {
                image::Rgba([0, 0, 0, 0])
            };

            let expected_pixel = if x < expected.width() && y < expected.height() {
                *expected.get_pixel(x, y)
            } else {
                image::Rgba([0, 0, 0, 0])
            };

            if pixels_are_similar(&actual_pixel, &expected_pixel) {
                matching_pixels += 1;
                // Semi-transparent green for matching pixels
                diff_image.put_pixel(x, y, image::Rgba([0, 255, 0, 64]));
            } else {
                // Bright red for differing pixels
                diff_image.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
    }

    let match_percentage = matching_pixels as f64 / total_pixels as f64;
    let diff_pixel_count = total_pixels - matching_pixels;

    ImageComparison {
        match_percentage,
        diff_image,
        diff_pixel_count,
        total_pixels,
    }
}

#[cfg(target_os = "macos")]
fn pixels_are_similar(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> bool {
    const TOLERANCE: i16 = 2;
    (a.0[0] as i16 - b.0[0] as i16).abs() <= TOLERANCE
        && (a.0[1] as i16 - b.0[1] as i16).abs() <= TOLERANCE
        && (a.0[2] as i16 - b.0[2] as i16).abs() <= TOLERANCE
        && (a.0[3] as i16 - b.0[3] as i16).abs() <= TOLERANCE
}

#[cfg(target_os = "macos")]
fn create_test_files(project_path: &Path) {
    // Create src directory
    let src_dir = project_path.join("src");
    std::fs::create_dir_all(&src_dir).expect("Failed to create src directory");

    // Create main.rs
    let main_rs = r#"fn main() {
    println!("Hello, world!");

    let x = 42;
    let y = x * 2;

    if y > 50 {
        println!("y is greater than 50");
    } else {
        println!("y is not greater than 50");
    }

    for i in 0..10 {
        println!("i = {}", i);
    }
}

fn helper_function(a: i32, b: i32) -> i32 {
    a + b
}

struct MyStruct {
    field1: String,
    field2: i32,
}

impl MyStruct {
    fn new(name: &str, value: i32) -> Self {
        Self {
            field1: name.to_string(),
            field2: value,
        }
    }

    fn get_value(&self) -> i32 {
        self.field2
    }
}
"#;
    std::fs::write(src_dir.join("main.rs"), main_rs).expect("Failed to write main.rs");

    // Create lib.rs
    let lib_rs = r#"//! A sample library for visual testing

pub mod utils;

/// A public function in the library
pub fn library_function() -> String {
    "Hello from lib".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        assert_eq!(library_function(), "Hello from lib");
    }
}
"#;
    std::fs::write(src_dir.join("lib.rs"), lib_rs).expect("Failed to write lib.rs");

    // Create utils.rs
    let utils_rs = r#"//! Utility functions

/// Format a number with commas
pub fn format_number(n: u64) -> String {
    let s = n.to_string();
    let mut result = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(c);
    }
    result.chars().rev().collect()
}

/// Calculate fibonacci number
pub fn fibonacci(n: u32) -> u64 {
    match n {
        0 => 0,
        1 => 1,
        _ => fibonacci(n - 1) + fibonacci(n - 2),
    }
}
"#;
    std::fs::write(src_dir.join("utils.rs"), utils_rs).expect("Failed to write utils.rs");

    // Create Cargo.toml
    let cargo_toml = r#"[package]
name = "test_project"
version = "0.1.0"
edition = "2021"

[dependencies]
"#;
    std::fs::write(project_path.join("Cargo.toml"), cargo_toml)
        .expect("Failed to write Cargo.toml");

    // Create README.md
    let readme = r#"# Test Project

This is a test project for visual testing of Zed.

## Features

- Feature 1
- Feature 2
- Feature 3

## Usage

```bash
cargo run
```
"#;
    std::fs::write(project_path.join("README.md"), readme).expect("Failed to write README.md");
}

#[cfg(target_os = "macos")]
fn init_app_state(cx: &mut App) -> Arc<AppState> {
    use fs::Fs;
    use session::Session;

    if !cx.has_global::<SettingsStore>() {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
    }

    // Use the real filesystem instead of FakeFs so we can access actual files on disk
    let fs: Arc<dyn Fs> = fs::RealFs::new(None, cx.background_executor().clone());
    <dyn Fs>::set_global(fs.clone(), cx);

    let languages = Arc::new(language::LanguageRegistry::test(
        cx.background_executor().clone(),
    ));
    let clock = Arc::new(clock::FakeSystemClock::new());
    let http_client = http_client::FakeHttpClient::with_404_response();
    let client = client::Client::new_anonymous(clock, http_client, cx);
    let session = cx.new(|cx| session::AppSession::new(Session::test(), cx));
    let user_store = cx.new(|cx| client::UserStore::new(client.clone(), cx));
    let workspace_store = cx.new(|cx| workspace::WorkspaceStore::new(client.clone(), cx));

    let app_state = Arc::new(AppState {
        client,
        managed_resources: AppState::create_managed_resources(fs.clone(), cx),
        fs,
        languages,
        user_store,
        workspace_store,
        build_window_options: |_, _| Default::default(),
        session,
    });
    AppState::set_global(app_state.clone(), cx);
    app_state
}

/// Runs visual tests for breakpoint hover states in the editor gutter.
///
/// This test captures three states:
/// 1. Gutter with line numbers, no breakpoint hover (baseline)
/// 2. Gutter with breakpoint hover indicator (gray circle)
/// 3. Gutter with breakpoint hover AND tooltip
#[cfg(target_os = "macos")]
fn run_breakpoint_hover_visual_tests(
    app_state: Arc<AppState>,
    cx: &mut VisualTestAppContext,
    update_baseline: bool,
) -> Result<TestResult> {
    // Create a temporary directory with a simple test file
    let temp_dir = tempfile::tempdir()?;
    let temp_path = temp_dir.keep();
    let canonical_temp = temp_path.canonicalize()?;
    let project_path = canonical_temp.join("project");
    std::fs::create_dir_all(&project_path)?;

    // Create a simple file with a few lines
    let src_dir = project_path.join("src");
    std::fs::create_dir_all(&src_dir)?;

    let test_content = r#"fn main() {
    println!("Hello");
    let x = 42;
}
"#;
    std::fs::write(src_dir.join("test.rs"), test_content)?;

    // Create a small window - just big enough to show gutter and a few lines
    let window_size = size(px(300.0), px(200.0));
    let bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: window_size,
    };

    // Create project
    let project = cx.update(|cx| {
        project::Project::local(
            app_state.client.clone(),
            app_state.managed_resources.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags {
                init_worktree_trust: false,
                ..Default::default()
            },
            cx,
        )
    });

    // Open workspace window
    let project_for_window = project;
    let app_state_for_window = app_state.clone();
    let workspace_window: WindowHandle<Workspace> = open_visual_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| Workspace::new(None, project_for_window, app_state_for_window, window, cx))
        },
    )
    .context("Failed to open breakpoint test window")?;

    cx.run_until_parked();

    // Add the project as a worktree
    let add_worktree_task = workspace_window
        .update(cx, |workspace, _window, cx| {
            let project = workspace.project().clone();
            project.update(cx, |project, cx| {
                project.find_or_create_worktree(&project_path, true, cx)
            })
        })
        .context("Failed to start adding worktree")?;

    cx.background_executor.allow_parking();
    let worktree_result = cx.foreground_executor.block_test(add_worktree_task);
    cx.background_executor.forbid_parking();
    worktree_result.context("Failed to add worktree")?;

    cx.run_until_parked();

    // Open the test file
    let open_file_task = workspace_window
        .update(cx, |workspace, window, cx| {
            let worktree = workspace.project().read(cx).worktrees(cx).next();
            if let Some(worktree) = worktree {
                let worktree_id = worktree.read(cx).id();
                let rel_path: std::sync::Arc<util::rel_path::RelPath> =
                    util::rel_path::rel_path("src/test.rs").into();
                let project_path: project::ProjectPath = (worktree_id, rel_path).into();
                Some(workspace.open_path(project_path, None, true, window, cx))
            } else {
                None
            }
        })
        .log_err()
        .flatten();

    if let Some(task) = open_file_task {
        cx.background_executor.allow_parking();
        cx.foreground_executor.block_test(task).log_err();
        cx.background_executor.forbid_parking();
    }

    cx.run_until_parked();

    // Wait for the editor to fully load
    for _ in 0..10 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Test 1: Gutter visible with line numbers, no breakpoint hover
    let test1_result = run_visual_test(
        "breakpoint_hover_none",
        workspace_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 2: Breakpoint hover indicator (circle) visible
    // The gutter is on the left side. We need to position the mouse over the gutter area
    // for line 1. The breakpoint indicator appears in the leftmost part of the gutter.
    //
    // The breakpoint hover requires multiple steps:
    // 1. Draw to register mouse listeners
    // 2. Mouse move to trigger gutter_hovered and create GutterHoverButton
    // 3. Wait 200ms for is_active to become true
    // 4. Draw again to render the indicator
    //
    // The gutter_position should be in the gutter area to trigger the gutter hover button.
    // The button_position should be directly over the breakpoint icon button for tooltip hover.
    // Based on debug output: button is at origin=(3.12, 66.5) with size=(14, 16)
    let gutter_position = point(px(30.0), px(85.0));
    let button_position = point(px(10.0), px(75.0)); // Center of the breakpoint button

    // Step 1: Initial draw to register mouse listeners
    cx.update_window(workspace_window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })?;
    cx.run_until_parked();

    // Step 2: Simulate mouse move into gutter area
    cx.simulate_mouse_move(
        workspace_window.into(),
        gutter_position,
        None,
        Modifiers::default(),
    );

    // Step 3: Advance clock past 200ms debounce
    cx.advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    // Step 4: Draw again to pick up the indicator state change
    cx.update_window(workspace_window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })?;
    cx.run_until_parked();

    // Step 5: Another mouse move to keep hover state active
    cx.simulate_mouse_move(
        workspace_window.into(),
        gutter_position,
        None,
        Modifiers::default(),
    );

    // Step 6: Final draw
    cx.update_window(workspace_window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })?;
    cx.run_until_parked();

    let test2_result = run_visual_test(
        "breakpoint_hover_circle",
        workspace_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 3: Breakpoint hover with tooltip visible
    // The tooltip delay is 500ms (TOOLTIP_SHOW_DELAY constant)
    // We need to position the mouse directly over the breakpoint button for the tooltip to show.
    // The button hitbox is approximately at (3.12, 66.5) with size (14, 16).

    // Move mouse directly over the button to trigger tooltip hover
    cx.simulate_mouse_move(
        workspace_window.into(),
        button_position,
        None,
        Modifiers::default(),
    );

    // Draw to register the button's tooltip hover listener
    cx.update_window(workspace_window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })?;
    cx.run_until_parked();

    // Move mouse over button again to trigger tooltip scheduling
    cx.simulate_mouse_move(
        workspace_window.into(),
        button_position,
        None,
        Modifiers::default(),
    );

    // Advance clock past TOOLTIP_SHOW_DELAY (500ms)
    cx.advance_clock(TOOLTIP_SHOW_DELAY + Duration::from_millis(100));
    cx.run_until_parked();

    // Draw to render the tooltip
    cx.update_window(workspace_window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })?;
    cx.run_until_parked();

    // Refresh window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    let test3_result = run_visual_test(
        "breakpoint_hover_tooltip",
        workspace_window.into(),
        cx,
        update_baseline,
    )?;

    // Clean up: remove worktrees to stop background scanning
    workspace_window
        .update(cx, |workspace, _window, cx| {
            let project = workspace.project().clone();
            project.update(cx, |project, cx| {
                let worktree_ids: Vec<_> =
                    project.worktrees(cx).map(|wt| wt.read(cx).id()).collect();
                for id in worktree_ids {
                    project.remove_worktree(id, cx);
                }
            });
        })
        .log_err();

    cx.run_until_parked();

    // Close the window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();

    cx.run_until_parked();

    // Give background tasks time to finish
    for _ in 0..15 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Return combined result
    match (&test1_result, &test2_result, &test3_result) {
        (TestResult::Passed, TestResult::Passed, TestResult::Passed) => Ok(TestResult::Passed),
        (TestResult::BaselineUpdated(p), _, _)
        | (_, TestResult::BaselineUpdated(p), _)
        | (_, _, TestResult::BaselineUpdated(p)) => Ok(TestResult::BaselineUpdated(p.clone())),
    }
}

/// Runs visual tests for the diff review button in git diff views.
///
/// This test captures three states:
/// 1. Diff view with feature flag enabled (button visible)
/// 2. Diff view with feature flag disabled (no button)
/// 3. Regular editor with feature flag enabled (no button - only shows in diff views)
#[cfg(target_os = "macos")]
fn run_diff_review_visual_tests(
    app_state: Arc<AppState>,
    cx: &mut VisualTestAppContext,
    update_baseline: bool,
) -> Result<TestResult> {
    // Create a temporary directory with test files and a real git repo
    let temp_dir = tempfile::tempdir()?;
    let temp_path = temp_dir.keep();
    let canonical_temp = temp_path.canonicalize()?;
    let project_path = canonical_temp.join("project");
    std::fs::create_dir_all(&project_path)?;

    // Initialize a real git repository
    std::process::Command::new("git")
        .args(["init"])
        .current_dir(&project_path)
        .output()?;

    // Configure git user for commits
    std::process::Command::new("git")
        .args(["config", "user.email", "test@test.com"])
        .current_dir(&project_path)
        .output()?;
    std::process::Command::new("git")
        .args(["config", "user.name", "Test User"])
        .current_dir(&project_path)
        .output()?;

    // Create a test file with original content
    let original_content = "// Original content\n";
    std::fs::write(project_path.join("station-view.tsx"), original_content)?;

    // Commit the original file
    std::process::Command::new("git")
        .args(["add", "station-view.tsx"])
        .current_dir(&project_path)
        .output()?;
    std::process::Command::new("git")
        .args(["commit", "-m", "Initial commit"])
        .current_dir(&project_path)
        .output()?;

    // Modify the file to create a diff
    let modified_content = r#"import { ScrollArea } from 'components';
import { ButtonAlt, Tooltip } from 'ui';
import { Message, FileEdit } from 'types';
import { TideChart } from 'charts';
"#;
    std::fs::write(project_path.join("station-view.tsx"), modified_content)?;

    // Create window for the diff view - sized to show just the editor
    let window_size = size(px(600.0), px(400.0));
    let bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: window_size,
    };

    // Create project
    let project = cx.update(|cx| {
        project::Project::local(
            app_state.client.clone(),
            app_state.managed_resources.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags {
                init_worktree_trust: false,
                ..Default::default()
            },
            cx,
        )
    });

    // Add the test directory as a worktree
    let add_worktree_task = project.update(cx, |project, cx| {
        project.find_or_create_worktree(&project_path, true, cx)
    });

    cx.background_executor.allow_parking();
    cx.foreground_executor
        .block_test(add_worktree_task)
        .log_err();
    cx.background_executor.forbid_parking();

    cx.run_until_parked();

    // Wait for worktree to be fully scanned and git status to be detected
    for _ in 0..5 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Test 1: Diff view with feature flag enabled
    // Enable the feature flag
    cx.update(|cx| {
        cx.update_flags(true, vec!["diff-review".to_string()]);
    });

    let project_for_window = project.clone();
    let app_state_for_window = app_state.clone();
    let workspace_window: WindowHandle<Workspace> = open_visual_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| Workspace::new(None, project_for_window, app_state_for_window, window, cx))
        },
    )
    .context("Failed to open diff review test window")?;

    cx.run_until_parked();

    // Create and add the ProjectDiff using the public deploy_at method
    workspace_window
        .update(cx, |workspace, window, cx| {
            ProjectDiff::deploy_at(workspace, None, window, cx);
        })
        .log_err();

    // Wait for diff to render
    for _ in 0..5 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 1: Diff with flag enabled
    let test1_result = run_visual_test(
        "diff_review_button_enabled",
        workspace_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 2: Diff view with feature flag disabled
    // Disable the feature flag
    cx.update(|cx| {
        cx.update_flags(false, vec![]);
    });

    // Refresh window
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Capture Test 2: Diff with flag disabled
    let test2_result = run_visual_test(
        "diff_review_button_disabled",
        workspace_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 3: Regular editor with flag enabled (should NOT show button)
    // Re-enable the feature flag
    cx.update(|cx| {
        cx.update_flags(true, vec!["diff-review".to_string()]);
    });

    // Create a new window with just a regular editor
    let project_for_window = project.clone();
    let app_state_for_window = app_state.clone();
    let regular_window: WindowHandle<Workspace> = open_visual_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| Workspace::new(None, project_for_window, app_state_for_window, window, cx))
        },
    )
    .context("Failed to open regular editor window")?;

    cx.run_until_parked();

    // Open a regular file (not a diff view)
    let open_file_task = regular_window
        .update(cx, |workspace, window, cx| {
            let worktree = workspace.project().read(cx).worktrees(cx).next();
            if let Some(worktree) = worktree {
                let worktree_id = worktree.read(cx).id();
                let rel_path: std::sync::Arc<util::rel_path::RelPath> =
                    util::rel_path::rel_path("station-view.tsx").into();
                let project_path: project::ProjectPath = (worktree_id, rel_path).into();
                Some(workspace.open_path(project_path, None, true, window, cx))
            } else {
                None
            }
        })
        .log_err()
        .flatten();

    if let Some(task) = open_file_task {
        cx.background_executor.allow_parking();
        cx.foreground_executor.block_test(task).log_err();
        cx.background_executor.forbid_parking();
    }

    // Wait for file to open
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 3: Regular editor with flag enabled (no button)
    let test3_result = run_visual_test(
        "diff_review_button_regular_editor",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 4: Show the diff review overlay on the regular editor
    regular_window
        .update(cx, |workspace, window, cx| {
            // Get the first editor from the workspace
            let editors: Vec<_> = workspace.items_of_type::<editor::Editor>(cx).collect();
            if let Some(editor) = editors.into_iter().next() {
                editor.update(cx, |editor, cx| {
                    editor.show_diff_review_overlay(DisplayRow(1)..DisplayRow(1), window, cx);
                });
            }
        })
        .log_err();

    // Wait for overlay to render
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 4: Regular editor with overlay shown
    let test4_result = run_visual_test(
        "diff_review_overlay_shown",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 5: Type text into the diff review prompt and submit it
    // First, get the prompt editor from the overlay and type some text
    regular_window
        .update(cx, |workspace, window, cx| {
            let editors: Vec<_> = workspace.items_of_type::<editor::Editor>(cx).collect();
            if let Some(editor) = editors.into_iter().next() {
                editor.update(cx, |editor, cx| {
                    // Get the prompt editor from the overlay and insert text
                    if let Some(prompt_editor) = editor.diff_review_prompt_editor().cloned() {
                        prompt_editor.update(cx, |prompt_editor: &mut editor::Editor, cx| {
                            prompt_editor.insert(
                                "This change needs better error handling",
                                window,
                                cx,
                            );
                        });
                    }
                });
            }
        })
        .log_err();

    // Wait for text to be inserted
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 5: Diff review overlay with typed text
    let test5_result = run_visual_test(
        "diff_review_overlay_with_text",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 6: Submit a comment to store it locally
    regular_window
        .update(cx, |workspace, window, cx| {
            let editors: Vec<_> = workspace.items_of_type::<editor::Editor>(cx).collect();
            if let Some(editor) = editors.into_iter().next() {
                editor.update(cx, |editor, cx| {
                    // Submit the comment that was typed in test 5
                    editor.submit_diff_review_comment(window, cx);
                });
            }
        })
        .log_err();

    // Wait for comment to be stored
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 6: Overlay with one stored comment
    let test6_result = run_visual_test(
        "diff_review_one_comment",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 7: Add more comments to show multiple comments expanded
    regular_window
        .update(cx, |workspace, window, cx| {
            let editors: Vec<_> = workspace.items_of_type::<editor::Editor>(cx).collect();
            if let Some(editor) = editors.into_iter().next() {
                editor.update(cx, |editor, cx| {
                    // Add second comment
                    if let Some(prompt_editor) = editor.diff_review_prompt_editor().cloned() {
                        prompt_editor.update(cx, |pe, cx| {
                            pe.insert("Second comment about imports", window, cx);
                        });
                    }
                    editor.submit_diff_review_comment(window, cx);

                    // Add third comment
                    if let Some(prompt_editor) = editor.diff_review_prompt_editor().cloned() {
                        prompt_editor.update(cx, |pe, cx| {
                            pe.insert("Third comment about naming conventions", window, cx);
                        });
                    }
                    editor.submit_diff_review_comment(window, cx);
                });
            }
        })
        .log_err();

    // Wait for comments to be stored
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 7: Overlay with multiple comments expanded
    let test7_result = run_visual_test(
        "diff_review_multiple_comments_expanded",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Test 8: Collapse the comments section
    regular_window
        .update(cx, |workspace, _window, cx| {
            let editors: Vec<_> = workspace.items_of_type::<editor::Editor>(cx).collect();
            if let Some(editor) = editors.into_iter().next() {
                editor.update(cx, |editor, cx| {
                    // Toggle collapse using the public method
                    editor.set_diff_review_comments_expanded(false, cx);
                });
            }
        })
        .log_err();

    // Wait for UI to update
    for _ in 0..3 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Refresh window
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    // Capture Test 8: Comments collapsed
    let test8_result = run_visual_test(
        "diff_review_comments_collapsed",
        regular_window.into(),
        cx,
        update_baseline,
    )?;

    // Clean up: remove worktrees to stop background scanning
    workspace_window
        .update(cx, |workspace, _window, cx| {
            let project = workspace.project().clone();
            project.update(cx, |project, cx| {
                let worktree_ids: Vec<_> =
                    project.worktrees(cx).map(|wt| wt.read(cx).id()).collect();
                for id in worktree_ids {
                    project.remove_worktree(id, cx);
                }
            });
        })
        .log_err();

    cx.run_until_parked();

    // Close windows
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();
    cx.update_window(regular_window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();

    cx.run_until_parked();

    // Give background tasks time to finish
    for _ in 0..15 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    // Return combined result
    let all_results = [
        &test1_result,
        &test2_result,
        &test3_result,
        &test4_result,
        &test5_result,
        &test6_result,
        &test7_result,
        &test8_result,
    ];

    // Combine results: if any test updated a baseline, return BaselineUpdated;
    // otherwise return Passed. The exhaustive match ensures the compiler
    // verifies we handle all TestResult variants.
    let result = all_results
        .iter()
        .fold(TestResult::Passed, |acc, r| match r {
            TestResult::Passed => acc,
            TestResult::BaselineUpdated(p) => TestResult::BaselineUpdated(p.clone()),
        });
    Ok(result)
}

#[cfg(target_os = "macos")]
struct ErrorWrappingTestView;

#[cfg(target_os = "macos")]
impl gpui::Render for ErrorWrappingTestView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use ui::{Button, Callout, IconName, LabelSize, Severity, prelude::*, v_flex};

        let long_error_message = "Could not save coastal_observation_reconciliation_2026.rs \
            because the volume /Volumes/FieldStation-Estuary-Backup is read-only. Unsaved \
            changes stay open in the editor. Check the disk permissions in Finder or choose \
            another folder with Save As, then try again.";

        let retry_description = "Retrying. Next attempt in 4 seconds (Attempt 1 of 2).";

        v_flex()
            .size_full()
            .bg(cx.theme().colors().background)
            .p_4()
            .gap_4()
            .child(
                Callout::new()
                    .icon(IconName::Warning)
                    .severity(Severity::Warning)
                    .title(long_error_message)
                    .description(retry_description),
            )
            .child(
                Callout::new()
                    .severity(Severity::Error)
                    .icon(IconName::XCircle)
                    .title("An Error Happened")
                    .description(long_error_message)
                    .actions_slot(Button::new("dismiss", "Dismiss").label_size(LabelSize::Small)),
            )
            .child(
                Callout::new()
                    .severity(Severity::Error)
                    .icon(IconName::XCircle)
                    .title(long_error_message)
                    .actions_slot(Button::new("retry", "Retry").label_size(LabelSize::Small)),
            )
    }
}

#[cfg(target_os = "macos")]
fn run_error_wrapping_visual_tests(
    _app_state: Arc<AppState>,
    cx: &mut VisualTestAppContext,
    update_baseline: bool,
) -> Result<TestResult> {
    let window_size = size(px(500.0), px(400.0));
    let bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: window_size,
    };

    let window = open_visual_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        |_window, cx| cx.new(|_| ErrorWrappingTestView),
    )
    .context("Failed to open error wrapping test window")?;

    cx.run_until_parked();

    cx.update_window(window.into(), |_, window, _cx| {
        window.refresh();
    })?;

    cx.run_until_parked();

    let test_result =
        run_visual_test("error_message_wrapping", window.into(), cx, update_baseline)?;

    cx.update_window(window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();

    cx.run_until_parked();

    for _ in 0..15 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    Ok(test_result)
}

#[cfg(target_os = "macos")]
/// Helper to create a project, add a worktree at the given path, and return the project.
fn create_project_with_worktree(
    worktree_dir: &Path,
    app_state: &Arc<AppState>,
    cx: &mut VisualTestAppContext,
) -> Result<Entity<Project>> {
    let project = cx.update(|cx| {
        project::Project::local(
            app_state.client.clone(),
            app_state.managed_resources.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags {
                init_worktree_trust: false,
                ..Default::default()
            },
            cx,
        )
    });

    let add_task = cx.update(|cx| {
        project.update(cx, |project, cx| {
            project.find_or_create_worktree(worktree_dir, true, cx)
        })
    });

    cx.background_executor.allow_parking();
    cx.foreground_executor
        .block_test(add_task)
        .context("Failed to add worktree")?;
    cx.background_executor.forbid_parking();

    cx.run_until_parked();
    Ok(project)
}

#[cfg(target_os = "macos")]
const CAPTURE_DIR_ENV: &str = "WORMS_CAPTURE_DIR";

#[cfg(target_os = "macos")]
const BASE_USER_SETTINGS: &str = r#"{ "enable_language_server": false }"#;

#[cfg(target_os = "macos")]
const README_TABS: [&str; 14] = [
    "Cargo.toml",
    "src/sample.rs",
    "src/main.rs",
    "src/tide.rs",
    "src/station.rs",
    "src/forecast.rs",
    "README.md",
    "data/stations.csv",
    "data/潮汐.csv",
    "data/résumé.md",
    "data/ملاحظات.md",
    "src/coastal_observation_reconciliation_2026.rs",
    "x",
    "src/🦀.rs",
];

#[cfg(target_os = "macos")]
const README_ACTIVE_TAB: &str = "src/sample.rs";

#[cfg(target_os = "macos")]
const README_UNTRACKED: &str = "data/stations.csv";

/// Vim reports this cursor as "Ln 13, Col 15", on the closing parenthesis of `.iter()`.
#[cfg(target_os = "macos")]
const README_CURSOR: language::Point = language::Point {
    row: 12,
    column: 14,
};

/// `(path, committed line, saved line, unsaved line)`. `README_FILES` holds the
/// unsaved line, so the scenes show both git changes and dirty tabs.
#[cfg(target_os = "macos")]
type ChangedLine = (&'static str, &'static str, &'static str, &'static str);

#[cfg(target_os = "macos")]
const README_CHANGED_LINES: [ChangedLine; 2] = [
    (
        "src/sample.rs",
        "/// Highest sample.",
        "/// Find the highest tide.",
        "/// Find the highest tide in the observation window.",
    ),
    (
        "src/forecast.rs",
        "/// Hours ahead.",
        "/// Forecast hours ahead.",
        "/// Forecast window, in hours ahead of the latest sample.",
    ),
];

#[cfg(target_os = "macos")]
const README_FILES: [(&str, &str); 19] = [
    (".gitignore", "/target\n"),
    (
        ".github/workflows/ci.yml",
        "name: CI\non: [push]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: cargo test\n",
    ),
    (
        "Cargo.toml",
        "[package]\nname = \"estuary\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n",
    ),
    (
        "Cargo.lock",
        "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\nname = \"estuary\"\nversion = \"0.1.0\"\n",
    ),
    (
        "README.md",
        "# Estuary\n\nTide observations from coastal stations, with a 48-hour high-water forecast.\n\n| Station    | Peak   |\n| ---------- | ------ |\n| Pier 7     | 2.70 m |\n| North Spit | 2.55 m |\n",
    ),
    ("x", "Gauge offsets, Pier 7: +0.03 m\n"),
    (
        "data/stations.csv",
        "station,minute,height_m\nPier 7,390,2.70\nPier 7,780,0.42\nNorth Spit,402,2.55\n",
    ),
    (
        "data/潮汐.csv",
        "观测站,分钟,潮高_m\n七号码头,390,2.70\n北沙嘴,402,2.55\n",
    ),
    (
        "data/résumé.md",
        "# Résumé des marées\n\nPleine mer à 06:30, 2,70 m au quai 7.\n",
    ),
    (
        "data/ملاحظات.md",
        "# ملاحظات الرصد\n\nالمد العالي عند الساعة 06:30 بارتفاع 2.70 م.\n",
    ),
    (
        "src/main.rs",
        r#"mod forecast;
mod sample;
mod station;
mod tide;

use station::Station;

fn main() {
    let station = Station::load("data/stations.csv");
    if let Some(high_water) = sample::peak(&station) {
        println!("High water at {}", high_water.label());
    }
}
"#,
    ),
    (
        "src/sample.rs",
        r#"use crate::station::Station;

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub minute: u16,
    pub height: f32,
}

/// Find the highest tide in the observation window.
pub fn peak(station: &Station) -> Option<&Sample> {
    station
        .samples
        .iter()
        .max_by(|a, b| a.height.total_cmp(&b.height))
}

impl Sample {
    pub fn label(&self) -> String {
        let hours = self.minute / 60;
        let minutes = self.minute % 60;
        format!("{hours:02}:{minutes:02} · {:.2} m", self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_high_water() {
        let tide = Sample { minute: 390, height: 2.7 };
        assert_eq!(tide.label(), "06:30 · 2.70 m");
    }
}
"#,
    ),
    (
        "src/station.rs",
        r#"use crate::sample::Sample;

pub struct Station {
    pub name: String,
    pub samples: Vec<Sample>,
}

impl Station {
    pub fn load(path: &str) -> Self {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        Self {
            name,
            samples: Vec::new(),
        }
    }
}
"#,
    ),
    (
        "src/tide.rs",
        r#"/// Semidiurnal tides repeat roughly every 12 hours and 25 minutes.
pub const TIDAL_PERIOD_MINUTES: u16 = 745;

pub fn phase(minute: u16) -> f32 {
    f32::from(minute % TIDAL_PERIOD_MINUTES) / f32::from(TIDAL_PERIOD_MINUTES)
}
"#,
    ),
    (
        "src/forecast.rs",
        r#"use crate::sample::Sample;
use crate::tide::{TIDAL_PERIOD_MINUTES, phase};

/// Forecast window, in hours ahead of the latest sample.
pub const HORIZON_HOURS: u16 = 48;

pub fn next_high_water(latest: &Sample) -> u16 {
    let remaining = 1.0 - phase(latest.minute);
    latest.minute + (remaining * f32::from(TIDAL_PERIOD_MINUTES)) as u16
}
"#,
    ),
    (
        "src/coastal_observation_reconciliation_2026.rs",
        r#"//! Reconciles hand-written field notes with gauge readings.

pub fn within_tolerance(gauge: f32, field: f32) -> bool {
    (gauge - field).abs() <= 0.05
}
"#,
    ),
    (
        "src/🦀.rs",
        "// Crab traps are checked at low water.\npub const CHECK_AT_LOW_WATER: bool = true;\n",
    ),
    (
        "src/io/reader.rs",
        "pub fn fields(line: &str) -> Vec<&str> {\n    line.split(',').collect()\n}\n",
    ),
    (
        "tests/data_files.rs",
        "#[test]\nfn stations_file_is_present() {\n    assert!(std::path::Path::new(\"data/stations.csv\").exists());\n}\n",
    ),
];

#[cfg(target_os = "macos")]
struct EditorScene {
    theme: &'static str,
    width: f32,
    height: f32,
    zoom_percent: u32,
}

#[cfg(target_os = "macos")]
impl EditorScene {
    fn file_name(&self) -> String {
        format!(
            "{}-{}-{}.png",
            self.theme.to_lowercase().replace(' ', "-"),
            self.width,
            self.zoom_percent
        )
    }

    /// Only a desktop-width window keeps room for the editor next to the project panel.
    fn shows_project_panel(&self) -> bool {
        self.width * 100.0 / self.zoom_percent as f32 >= 1024.0
    }
}

#[cfg(target_os = "macos")]
fn editor_scenes() -> Vec<EditorScene> {
    const VIEWPORTS: [(f32, f32); 3] = [(1440.0, 864.0), (768.0, 760.0), (375.0, 740.0)];
    let mut scenes = Vec::new();
    for theme in ["Apollo Dark", "Apollo Light"] {
        for zoom_percent in [100, 200] {
            for (width, height) in VIEWPORTS {
                scenes.push(EditorScene {
                    theme,
                    width,
                    height,
                    zoom_percent,
                });
            }
        }
    }
    scenes
}

#[cfg(target_os = "macos")]
fn editor_scene_settings(
    scene: &EditorScene,
    base_ui_font_size: f32,
    base_buffer_font_size: f32,
) -> String {
    let scale = scene.zoom_percent as f32 / 100.0;
    serde_json::json!({
        "theme": scene.theme,
        "ui_font_size": base_ui_font_size * scale,
        "buffer_font_size": base_buffer_font_size * scale,
        "tab_bar": { "wrap": true },
        "project_panel": { "dock": "left" },
        "soft_wrap": "editor_width",
        // A blinking cursor could be captured in its hidden phase.
        "cursor_blink": false,
        "enable_language_server": false,
    })
    .to_string()
}

#[cfg(target_os = "macos")]
fn capture_dir_from(value: OsString) -> Result<PathBuf> {
    let path = PathBuf::from(value);
    anyhow::ensure!(
        path.is_absolute(),
        "{CAPTURE_DIR_ENV} must be an absolute directory, got {path:?}"
    );
    Ok(path)
}

#[cfg(target_os = "macos")]
fn apply_user_settings(settings: &str, cx: &mut VisualTestAppContext) -> Result<()> {
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| store.set_user_settings(settings, cx))
    })
    .result()
    .context("Failed to apply visual test settings")?;
    cx.run_until_parked();
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_git(project_dir: &Path, args: &[&str]) -> Result<()> {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Worms Visual Tests",
            "-c",
            "user.email=visual-tests@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(project_dir)
        .output()
        .context("Failed to run git")?;
    anyhow::ensure!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_readme_files(
    project_dir: &Path,
    line_version: impl Fn(&ChangedLine) -> &'static str,
) -> Result<()> {
    for (relative_path, contents) in README_FILES {
        let contents = README_CHANGED_LINES
            .iter()
            .filter(|change| change.0 == relative_path)
            .fold(contents.to_string(), |contents, change| {
                contents.replace(change.3, line_version(change))
            });
        let path = project_dir.join(relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, contents)
            .with_context(|| format!("Failed to write {}", path.display()))?;
    }
    Ok(())
}

/// Commits an earlier version of the changed lines so git reports the saved
/// files as modified.
#[cfg(target_os = "macos")]
fn create_readme_project(project_dir: &Path) -> Result<()> {
    write_readme_files(project_dir, |change| change.1)?;
    run_git(project_dir, &["init", "--quiet", "--initial-branch=main"])?;
    run_git(project_dir, &["add", "--all"])?;
    // Leave one file untracked so the scenes show a new file's tab color.
    run_git(
        project_dir,
        &["rm", "--cached", "--quiet", README_UNTRACKED],
    )?;
    run_git(
        project_dir,
        &[
            "commit",
            "--quiet",
            "--message",
            "Record estuary observations",
        ],
    )?;
    write_readme_files(project_dir, |change| change.2)
}

#[cfg(target_os = "macos")]
fn run_readme_editor_scenes(
    app_state: &Arc<AppState>,
    output_dir: &Path,
    cx: &mut VisualTestAppContext,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(output_dir)
        .with_context(|| format!("Failed to create {}", output_dir.display()))?;
    let directory = tempfile::tempdir()?;
    let project_dir = directory.path().canonicalize()?.join("estuary");
    create_readme_project(&project_dir)?;

    let (vim_enabled, base_ui_font_size, base_buffer_font_size) = cx.update(|cx| {
        let settings = ThemeSettings::get_global(cx);
        (
            vim_mode_setting::VimModeSetting::is_enabled(cx),
            f32::from(settings.ui_font_size_settings()),
            f32::from(settings.buffer_font_size_settings()),
        )
    });
    anyhow::ensure!(vim_enabled, "Vim mode must be on by default");

    let mut captured = Vec::new();
    for scene in editor_scenes() {
        let file_name = scene.file_name();
        apply_user_settings(
            &editor_scene_settings(&scene, base_ui_font_size, base_buffer_font_size),
            cx,
        )?;
        let active_theme = cx.update(|cx| {
            theme_settings::reload_theme(cx);
            app_state.languages.set_theme(cx.theme().clone());
            cx.theme().name.clone()
        });
        anyhow::ensure!(
            active_theme == scene.theme,
            "{} is not a bundled theme (active theme: {active_theme})",
            scene.theme
        );

        let output_path = output_dir.join(&file_name);
        capture_editor_scene(app_state, &project_dir, &scene, &output_path, cx)
            .with_context(|| format!("Failed to capture {file_name}"))?;
        println!("  Screenshot saved to: {}", output_path.display());
        captured.push(output_path);
    }

    apply_user_settings(BASE_USER_SETTINGS, cx)?;
    Ok(captured)
}

#[cfg(target_os = "macos")]
fn capture_editor_scene(
    app_state: &Arc<AppState>,
    project_dir: &Path,
    scene: &EditorScene,
    output_path: &Path,
    cx: &mut VisualTestAppContext,
) -> Result<()> {
    let project = create_project_with_worktree(project_dir, app_state, cx)?;
    let bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: size(px(scene.width), px(scene.height)),
    };
    let app_state_for_window = app_state.clone();
    let workspace_window: WindowHandle<Workspace> = open_visual_window(
        cx,
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| Workspace::new(None, project, app_state_for_window, window, cx))
        },
    )
    .context("Failed to open README scene window")?;
    cx.run_until_parked();

    let result = render_editor_scene(workspace_window, scene, output_path, cx);

    workspace_window
        .update(cx, |workspace, _window, cx| {
            workspace.project().update(cx, |project, cx| {
                let worktree_ids: Vec<_> = project
                    .worktrees(cx)
                    .map(|worktree| worktree.read(cx).id())
                    .collect();
                for worktree_id in worktree_ids {
                    project.remove_worktree(worktree_id, cx);
                }
            });
        })
        .log_err();
    cx.run_until_parked();
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.remove_window();
    })
    .log_err();
    for _ in 0..15 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }

    result
}

#[cfg(target_os = "macos")]
fn render_editor_scene(
    workspace_window: WindowHandle<Workspace>,
    scene: &EditorScene,
    output_path: &Path,
    cx: &mut VisualTestAppContext,
) -> Result<()> {
    // The mode indicator only follows Vim instances created after it, so the
    // status bar must exist before any file opens.
    workspace_window.update(cx, |workspace, window, cx| {
        let diagnostic_summary =
            cx.new(|cx| diagnostics::items::DiagnosticIndicator::new(workspace, cx));
        let active_buffer_encoding =
            cx.new(|_| encoding_selector::ActiveBufferEncoding::new(workspace));
        let active_buffer_language =
            cx.new(|_| language_selector::ActiveBufferLanguage::new(workspace));
        let cursor_position =
            cx.new(|_| go_to_line::cursor_position::CursorPosition::new(workspace));
        let vim_mode_indicator = cx.new(|cx| vim::ModeIndicator::new(window, cx));
        workspace.status_bar().update(cx, |status_bar, cx| {
            status_bar.add_left_item(diagnostic_summary, window, cx);
            status_bar.add_right_item(active_buffer_encoding, window, cx);
            status_bar.add_right_item(active_buffer_language, window, cx);
            status_bar.add_right_item(cursor_position, window, cx);
            status_bar.add_right_item(vim_mode_indicator, window, cx);
        });
    })?;

    let (weak_workspace, async_window_cx) = workspace_window
        .update(cx, |workspace, window, cx| {
            (workspace.weak_handle(), window.to_async(cx))
        })?;
    cx.background_executor.allow_parking();
    let panel = cx
        .foreground_executor
        .block_test(ProjectPanel::load(weak_workspace, async_window_cx));
    cx.background_executor.forbid_parking();
    let panel = panel.context("Failed to load project panel")?;
    workspace_window.update(cx, |workspace, window, cx| {
        workspace.add_panel(panel, window, cx);
        if scene.shows_project_panel() {
            workspace.open_panel::<ProjectPanel>(window, cx);
        }
    })?;
    cx.run_until_parked();

    let worktree_id = workspace_window
        .update(cx, |workspace, _window, cx| {
            workspace
                .project()
                .read(cx)
                .worktrees(cx)
                .next()
                .map(|worktree| worktree.read(cx).id())
        })?
        .context("README project has no worktree")?;

    for relative_path in README_TABS {
        let editor = open_readme_tab(workspace_window, worktree_id, relative_path, cx)?;
        if relative_path == "data/ملاحظات.md" {
            workspace_window.update(cx, |workspace, _, cx| -> Result<()> {
                anyhow::ensure!(
                    workspace.active_item_as::<Editor>(cx).as_ref() == Some(&editor),
                    "RTL tab was not activated"
                );
                anyhow::ensure!(
                    editor.read(cx).text(cx).contains("ملاحظات الرصد"),
                    "RTL sample text was lost"
                );
                Ok(())
            })??;
        }
        for (changed_path, _, saved_line, unsaved_line) in README_CHANGED_LINES {
            if changed_path == relative_path {
                replace_unsaved_line(&editor, saved_line, unsaved_line, cx)
                    .with_context(|| format!("Failed to edit {relative_path}"))?;
            }
        }
    }
    let editor = open_readme_tab(workspace_window, worktree_id, README_ACTIVE_TAB, cx)?;

    workspace_window.update(cx, |workspace, window, cx| {
        if !scene.shows_project_panel() {
            workspace.close_panel::<ProjectPanel>(window, cx);
        }
        editor.update(cx, |editor, cx| {
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([README_CURSOR..README_CURSOR]);
            });
        });
        editor.focus_handle(cx).focus(window, cx);
    })?;

    for _ in 0..10 {
        cx.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    cx.update_window(workspace_window.into(), |_, window, _cx| {
        window.refresh();
    })?;
    cx.run_until_parked();

    workspace_window.update(cx, |workspace, window, cx| -> Result<()> {
        let pane = workspace.active_pane().read(cx);
        anyhow::ensure!(pane.items_len() == README_TABS.len(), "missing sample tabs");
        anyhow::ensure!(
            workspace.panel::<ProjectPanel>(cx).is_some(),
            "project panel unavailable"
        );
        let editor = editor.read(cx);
        anyhow::ensure!(
            editor.focus_handle(cx).is_focused(window),
            "editor lost focus"
        );
        anyhow::ensure!(
            editor.cursor_shape() == language::CursorShape::Block,
            "expected Vim block cursor"
        );
        let bounds = editor.last_bounds().context("editor was not laid out")?;
        let viewport = window.viewport_size();
        anyhow::ensure!(
            bounds.size.width >= viewport.width * 0.5
                && bounds.size.height >= viewport.height * 0.5
                && bounds.right() <= viewport.width + px(1.)
                && bounds.bottom() <= viewport.height + px(1.),
            "editor bounds {bounds:?} do not fit {viewport:?}"
        );
        Ok(())
    })??;
    let mut screenshot = screenshot::capture(workspace_window.into(), cx)?;
    if scene.shows_project_panel() {
        let scale = screenshot.width() as f32 / scene.width;
        draw_readme_controls(&mut screenshot, scale);
    }
    screenshot
        .save(output_path)
        .with_context(|| format!("Failed to save {}", output_path.display()))?;
    if scene.shows_project_panel() {
        // Exercise the same open files with scrolling tabs, then restore the
        // wrapped layout before capturing the terminal.
        let wrapped_top = editor.read_with(cx, |editor, _| {
            editor.last_bounds().map(|bounds| bounds.top())
        });
        for wrap in [false, true] {
            cx.update(|cx| {
                SettingsStore::update_global(cx, |store, cx| {
                    store.update_user_settings(cx, |settings| {
                        settings.tab_bar.get_or_insert_default().wrap = Some(wrap);
                    });
                });
            });
            cx.update_window(workspace_window.into(), |_, window, _| window.refresh())?;
            cx.advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            if !wrap {
                let top = editor.read_with(cx, |editor, _| {
                    editor.last_bounds().map(|bounds| bounds.top())
                });
                anyhow::ensure!(
                    top.zip(wrapped_top)
                        .is_some_and(|(single, wrapped)| single < wrapped),
                    "switching to one row did not reclaim editor space"
                );
                screenshot::capture(workspace_window.into(), cx)?
                    .save(output_path.with_extension("single-row.png"))?;
            }
        }

        // Use the real terminal renderer without spawning a login shell or reading its history.
        let task = workspace_window.update(cx, |workspace, window, cx| {
            terminal_view::terminal_panel::TerminalPanel::add_center_terminal(
                workspace,
                window,
                cx,
                |_, cx| {
                    let terminal = cx.new(|cx| {
                        terminal::TerminalBuilder::new_display_only(
                            terminal::terminal_settings::CursorShape::default(),
                            terminal::terminal_settings::AlternateScroll::On,
                            None,
                            0,
                            cx.background_executor(),
                            util::paths::PathStyle::local(),
                        )
                        .subscribe(cx)
                    });
                    gpui::Task::ready(Ok(terminal))
                },
            )
        })?;
        let terminal = cx.foreground_executor.block_test(task)?;
        terminal.update(cx, |terminal, cx| {
            terminal.write_output(b"$ pwd\r\n/estuary\r\n$ ", cx);
        })?;
        cx.run_until_parked();
        let terminal_focused = workspace_window.update(cx, |workspace, window, cx| {
            workspace
                .active_item_as::<terminal_view::TerminalView>(cx)
                .is_some_and(|view| view.focus_handle(cx).contains_focused(window, cx))
        })?;
        anyhow::ensure!(terminal_focused, "terminal did not take focus");
        let terminal_image = screenshot::capture(workspace_window.into(), cx)?;
        terminal_image.save(output_path.with_extension("terminal.png"))?;
    }
    Ok(())
}

/// GPUI captures omit AppKit chrome. Composite the three controls only in README frames.
#[cfg(target_os = "macos")]
fn draw_readme_controls(frame: &mut RgbaImage, scale: f32) {
    use image::Pixel as _;

    let radius = 6.0 * scale;
    for (x, [r, g, b]) in [
        (20., [255, 95, 87]),
        (40., [254, 188, 46]),
        (60., [40, 200, 64]),
    ] {
        let (cx, cy) = (x * scale, 17.0 * scale);
        for y in (cy - radius) as u32..(cy + radius).ceil() as u32 {
            for x in (cx - radius) as u32..(cx + radius).ceil() as u32 {
                let distance = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
                if let Some(pixel) = frame.get_pixel_mut_checked(x, y) {
                    pixel.blend(&image::Rgba([r, g, b, (255.0 * coverage) as u8]));
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn open_readme_tab(
    workspace_window: WindowHandle<Workspace>,
    worktree_id: project::WorktreeId,
    relative_path: &str,
    cx: &mut VisualTestAppContext,
) -> Result<Entity<Editor>> {
    let worktree_path: Arc<util::rel_path::RelPath> =
        util::rel_path::RelPath::from_unix_str(relative_path)?.into();
    let path: project::ProjectPath = (worktree_id, worktree_path).into();
    let open_task = workspace_window.update(cx, |workspace, window, cx| {
        workspace.open_path(path, None, true, window, cx)
    })?;
    cx.background_executor.allow_parking();
    let item = cx.foreground_executor.block_test(open_task);
    cx.background_executor.forbid_parking();
    let item = item.with_context(|| format!("Failed to open {relative_path}"))?;
    cx.run_until_parked();
    item.downcast::<Editor>()
        .with_context(|| format!("{relative_path} did not open in an editor"))
}

#[cfg(target_os = "macos")]
fn replace_unsaved_line(
    editor: &Entity<Editor>,
    saved_line: &str,
    unsaved_line: &str,
    cx: &mut VisualTestAppContext,
) -> Result<()> {
    cx.update(|cx| {
        let buffer = editor
            .read(cx)
            .buffer()
            .read(cx)
            .as_singleton()
            .context("editor has no single buffer")?;
        buffer.update(cx, |buffer, cx| {
            let start = buffer
                .text()
                .find(saved_line)
                .with_context(|| format!("missing line {saved_line:?}"))?;
            buffer.edit([(start..start + saved_line.len(), unsaved_line)], None, cx);
            anyhow::Ok(())
        })
    })
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn readme_scenes_cover_apollo_themes_widths_and_zoom_levels() {
        let scenes = editor_scenes();
        let file_names: Vec<String> = scenes.iter().map(EditorScene::file_name).collect();

        assert_eq!(file_names.len(), 12);
        for theme in ["apollo-dark", "apollo-light"] {
            for width in [1440, 768, 375] {
                for zoom in [100, 200] {
                    let expected = format!("{theme}-{width}-{zoom}.png");
                    assert!(file_names.contains(&expected), "missing {expected}");
                }
            }
        }
        assert!(
            scenes
                .iter()
                .all(|scene| ["Apollo Dark", "Apollo Light"].contains(&scene.theme))
        );
        let scenes_with_project_panel: Vec<String> = scenes
            .iter()
            .filter(|scene| scene.shows_project_panel())
            .map(EditorScene::file_name)
            .collect();
        assert_eq!(
            scenes_with_project_panel,
            ["apollo-dark-1440-100.png", "apollo-light-1440-100.png"]
        );
    }

    #[test]
    fn readme_controls_only_touch_the_reserved_title_bar_area() {
        let background = image::Rgba([29, 32, 33, 255]);
        for scale in [1, 2] {
            let mut frame = RgbaImage::from_pixel(100 * scale, 50 * scale, background);
            draw_readme_controls(&mut frame, scale as f32);
            for (x, color) in [
                (20, [255, 95, 87]),
                (40, [254, 188, 46]),
                (60, [40, 200, 64]),
            ] {
                assert_eq!(frame.get_pixel(x * scale, 17 * scale).0[..3], color);
            }
            for (x, y, pixel) in frame.enumerate_pixels() {
                if x >= 70 * scale || y >= 34 * scale {
                    assert_eq!(*pixel, background);
                }
            }
        }
    }

    #[test]
    fn editor_scene_settings_double_font_sizes_and_wrap_tabs() -> Result<()> {
        let scene = EditorScene {
            theme: "Apollo Light",
            width: 768.0,
            height: 760.0,
            zoom_percent: 200,
        };

        let settings: serde_json::Value =
            serde_json::from_str(&editor_scene_settings(&scene, 13.0, 14.0))?;

        assert_eq!(settings["theme"], "Apollo Light");
        assert_eq!(settings["ui_font_size"], 26.0);
        assert_eq!(settings["buffer_font_size"], 28.0);
        assert_eq!(settings["tab_bar"]["wrap"], true);
        assert_eq!(settings["enable_language_server"], false);
        Ok(())
    }

    #[test]
    fn capture_dir_must_be_explicit_and_absolute() -> Result<()> {
        assert!(capture_dir_from("".into()).is_err());
        assert!(capture_dir_from("relative/captures".into()).is_err());
        assert_eq!(
            capture_dir_from("/tmp/worms-captures".into())?,
            PathBuf::from("/tmp/worms-captures")
        );
        Ok(())
    }

    #[test]
    fn readme_project_has_unicode_tabs_and_uncommitted_changes() -> Result<()> {
        let temp_dir = tempfile::tempdir()?;
        create_readme_project(temp_dir.path())?;

        for tab in README_TABS {
            assert!(temp_dir.path().join(tab).is_file(), "missing {tab}");
        }
        let sample = std::fs::read_to_string(temp_dir.path().join("src/sample.rs"))?;
        assert!(sample.contains("pub fn peak(station: &Station) -> Option<&Sample>"));

        let status = std::process::Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(temp_dir.path())
            .output()?;
        let status = String::from_utf8(status.stdout)?;
        assert!(status.contains(" M src/sample.rs"), "{status}");
        assert!(status.contains(" M src/forecast.rs"), "{status}");
        assert!(
            status.contains(&format!("?? {README_UNTRACKED}")),
            "{status}"
        );
        Ok(())
    }
}

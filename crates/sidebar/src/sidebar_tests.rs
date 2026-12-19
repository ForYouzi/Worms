use super::*;
use fs::{FakeFs, Fs};
use gpui::{Bounds, Modifiers, TestAppContext, VisualTestContext};
use project::Project;
use serde_json::json;
use settings::SettingsStore;
use util::path;
use workspace::ProjectGroup;

/// Opens `alpha` and `beta` in one window and lists `gamma` as a project
/// whose workspace is not loaded, so activating it has to reopen it.
async fn setup_sidebar(
    cx: &mut TestAppContext,
) -> (
    Entity<MultiWorkspace>,
    Entity<Sidebar>,
    [ProjectGroupKey; 3],
    &mut VisualTestContext,
) {
    cx.update(|cx| {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
        cx.set_global(db::AppDatabase::test_new());
        theme_settings::init(theme::LoadThemes::JustBase, cx);
    });
    let fs = FakeFs::new(cx.executor());
    for root in [path!("/alpha"), path!("/beta"), path!("/gamma")] {
        fs.insert_tree(root, json!({ "file.txt": "" })).await;
    }
    cx.update(|cx| <dyn Fs>::set_global(fs.clone(), cx));

    let project_alpha = Project::test(fs.clone(), [path!("/alpha").as_ref()], cx).await;
    let project_beta = Project::test(fs.clone(), [path!("/beta").as_ref()], cx).await;
    let project_gamma = Project::test(fs, [path!("/gamma").as_ref()], cx).await;
    let keys = [&project_alpha, &project_beta, &project_gamma]
        .map(|project| project.read_with(cx, |project, cx| project.project_group_key(cx)));
    let gamma = keys[2].clone();

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project_alpha, window, cx));
    let sidebar = multi_workspace.update_in(cx, |multi_workspace, window, cx| {
        let multi_workspace_entity = cx.entity();
        let sidebar = cx.new(|cx| Sidebar::new(multi_workspace_entity, window, cx));
        multi_workspace.register_sidebar(sidebar.clone(), cx);
        multi_workspace.test_add_workspace(project_beta, window, cx);
        multi_workspace.test_add_project_group(ProjectGroup {
            key: gamma,
            workspaces: Vec::new(),
            expanded: true,
        });
        multi_workspace.open_sidebar(cx);
        sidebar
    });
    cx.run_until_parked();
    (multi_workspace, sidebar, keys, cx)
}

fn rows(sidebar: &Entity<Sidebar>, cx: &mut VisualTestContext) -> Vec<(String, bool)> {
    sidebar.read_with(cx, |sidebar, cx| {
        sidebar
            .project_rows(cx)
            .into_iter()
            .map(|row| (row.label.to_string(), row.is_active))
            .collect()
    })
}

fn active_key(
    multi_workspace: &Entity<MultiWorkspace>,
    cx: &mut VisualTestContext,
) -> ProjectGroupKey {
    multi_workspace.read_with(cx, |multi_workspace, cx| {
        multi_workspace.workspace().read(cx).project_group_key(cx)
    })
}

fn rendered_bounds(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("`{selector}` is not rendered"))
}

fn workspace_count(multi_workspace: &Entity<MultiWorkspace>, cx: &mut VisualTestContext) -> usize {
    multi_workspace.read_with(cx, |multi_workspace, _| {
        multi_workspace.workspaces().count()
    })
}

#[gpui::test]
async fn test_sidebar_lists_open_projects(cx: &mut TestAppContext) {
    let (_multi_workspace, sidebar, _keys, cx) = setup_sidebar(cx).await;

    assert_eq!(
        rows(&sidebar, cx),
        vec![
            ("beta".to_string(), true),
            ("alpha".to_string(), false),
            ("gamma".to_string(), false),
        ]
    );
}

#[gpui::test]
async fn test_sidebar_switches_between_loaded_projects(cx: &mut TestAppContext) {
    let (multi_workspace, sidebar, [alpha, beta, _gamma], cx) = setup_sidebar(cx).await;
    assert_eq!(active_key(&multi_workspace, cx), beta);

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.activate_project(&alpha, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(active_key(&multi_workspace, cx), alpha);
    assert_eq!(
        workspace_count(&multi_workspace, cx),
        2,
        "switching keeps both projects open"
    );

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.cycle_project(false, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(active_key(&multi_workspace, cx), beta);
    assert_eq!(workspace_count(&multi_workspace, cx), 2);
}

#[gpui::test]
async fn test_sidebar_reopens_unloaded_project(cx: &mut TestAppContext) {
    let (multi_workspace, sidebar, [_alpha, _beta, gamma], cx) = setup_sidebar(cx).await;
    assert_eq!(workspace_count(&multi_workspace, cx), 2);

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.activate_project(&gamma, window, cx);
    });
    cx.run_until_parked();

    assert_eq!(active_key(&multi_workspace, cx), gamma);
    assert_eq!(workspace_count(&multi_workspace, cx), 3);
    assert_eq!(
        rows(&sidebar, cx),
        vec![
            ("beta".to_string(), false),
            ("alpha".to_string(), false),
            ("gamma".to_string(), true),
        ],
        "reopening a project keeps its place in the list"
    );
}

#[gpui::test]
async fn test_sidebar_keyboard_selection_activates_project(cx: &mut TestAppContext) {
    let (multi_workspace, sidebar, [alpha, _beta, _gamma], cx) = setup_sidebar(cx).await;

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.prepare_for_focus(window, cx);
        assert_eq!(
            sidebar.selection,
            Some(0),
            "focus starts on the active project"
        );
        sidebar.select_next(&SelectNext, window, cx);
        sidebar.select_next(&SelectNext, window, cx);
        assert_eq!(sidebar.selection, Some(2));
        sidebar.select_next(&SelectNext, window, cx);
        assert_eq!(
            sidebar.selection,
            Some(0),
            "selection wraps to the first project"
        );
        sidebar.select_previous(&SelectPrevious, window, cx);
        assert_eq!(
            sidebar.selection,
            Some(2),
            "selection wraps to the last project"
        );
        sidebar.select_first(&SelectFirst, window, cx);
        assert_eq!(sidebar.selection, Some(0));
        sidebar.select_last(&SelectLast, window, cx);
        sidebar.select_previous(&SelectPrevious, window, cx);
        assert_eq!(sidebar.selection, Some(1));
        sidebar.confirm(&Confirm, window, cx);
    });
    cx.run_until_parked();

    assert_eq!(active_key(&multi_workspace, cx), alpha);
}

#[gpui::test]
async fn test_sidebar_width_is_clamped_and_restored(cx: &mut TestAppContext) {
    let (_multi_workspace, sidebar, _keys, cx) = setup_sidebar(cx).await;

    let state = sidebar.update(cx, |sidebar, cx| {
        assert_eq!(sidebar.width(cx), DEFAULT_WIDTH);
        sidebar.set_width(Some(px(10_000.)), cx);
        assert_eq!(sidebar.width(cx), MAX_WIDTH);
        sidebar.serialized_state(cx)
    });
    let state = state.expect("a resized sidebar serializes its width");

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.set_width(None, cx);
        assert_eq!(sidebar.width(cx), DEFAULT_WIDTH);
        sidebar.restore_serialized_state(&state, window, cx);
        assert_eq!(sidebar.width(cx), MAX_WIDTH);
    });
}

#[gpui::test]
async fn test_sidebar_header_close_button_closes_sidebar(cx: &mut TestAppContext) {
    let (multi_workspace, _sidebar, _keys, cx) = setup_sidebar(cx).await;
    assert!(multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.sidebar_open()));

    // Closing reads the sidebar, so a handler that leased it would panic here.
    let close_button = rendered_bounds("workspace-sidebar-close", cx);
    cx.simulate_click(close_button.center(), Modifiers::none());
    cx.run_until_parked();

    assert!(!multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.sidebar_open()));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("workspace-sidebar-close").is_none());
}

#[gpui::test]
async fn test_sidebar_row_close_button_closes_only_that_project(cx: &mut TestAppContext) {
    let (multi_workspace, sidebar, [_alpha, beta, _gamma], cx) = setup_sidebar(cx).await;
    assert_eq!(workspace_count(&multi_workspace, cx), 2);

    let alpha_row = rendered_bounds("workspace-sidebar-project-1", cx);
    cx.simulate_mouse_move(alpha_row.center(), None, Modifiers::none());
    let close_button = rendered_bounds("workspace-sidebar-close-project-1", cx);
    cx.simulate_click(close_button.center(), Modifiers::none());
    cx.run_until_parked();

    assert_eq!(
        rows(&sidebar, cx),
        vec![("beta".to_string(), true), ("gamma".to_string(), false)]
    );
    assert_eq!(
        active_key(&multi_workspace, cx),
        beta,
        "closing another project must not activate it"
    );
    assert_eq!(workspace_count(&multi_workspace, cx), 1);
}

#[gpui::test]
async fn test_sidebar_cancel_returns_focus_to_active_workspace(cx: &mut TestAppContext) {
    let (multi_workspace, sidebar, _keys, cx) = setup_sidebar(cx).await;

    multi_workspace.update_in(cx, |multi_workspace, window, cx| {
        multi_workspace.focus_sidebar(window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(sidebar.read(cx).focus_handle.contains_focused(window, cx));
        assert_eq!(sidebar.read(cx).selection, Some(0));
    });

    cx.dispatch_action(Cancel);
    cx.run_until_parked();

    cx.update(|window, cx| {
        let workspace = multi_workspace.read(cx).workspace().clone();
        assert!(!sidebar.read(cx).focus_handle.contains_focused(window, cx));
        assert!(
            workspace
                .read(cx)
                .fallback_focus_handle(window, cx)
                .contains_focused(window, cx),
            "cancel returns focus to the active workspace"
        );
        assert_eq!(sidebar.read(cx).selection, None);
    });
    assert!(
        multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.sidebar_open()),
        "cancel keeps the project switcher open"
    );
}

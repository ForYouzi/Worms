use gpui::{
    Action as _, AnyElement, App, Context, Decorations, Entity, FocusHandle, Focusable, KeyContext,
    Pixels, Render, Role, SharedString, TaskExt, WeakEntity, Window, prelude::*, px,
};
use menu::{Cancel, Confirm, SelectFirst, SelectLast, SelectNext, SelectPrevious};
use platform_title_bar::{SidebarWindowControls, TitleBarSettings, apply_title_bar_insets};
use remote::RemoteConnectionOptions;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use theme::{ActiveTheme, CLIENT_SIDE_DECORATION_ROUNDING};
use ui::{ListItem, ListItemSpacing, Tab, Tooltip, prelude::*, utils::platform_title_bar_height};
use util::ResultExt as _;
use workspace::{
    CloseWindow, MultiWorkspace, MultiWorkspaceEvent, Open, OpenMode, ProjectGroupKey,
    Sidebar as WorkspaceSidebar, SidebarEvent, SidebarSide, ToggleWorkspaceSidebar, Workspace,
};

#[cfg(test)]
mod sidebar_tests;

gpui::actions!(
    dev,
    [
        /// Dumps multi-workspace state (projects and worktrees) into a new buffer.
        DumpWorkspaceInfo,
    ]
);

const DEFAULT_WIDTH: Pixels = px(240.);
const MIN_WIDTH: Pixels = px(160.);
const MAX_WIDTH: Pixels = px(480.);

#[derive(Default, Serialize, Deserialize)]
struct SerializedSidebar {
    #[serde(default)]
    width: Option<f32>,
}

struct ProjectRow {
    key: ProjectGroupKey,
    label: SharedString,
    is_active: bool,
}

/// A compact project switcher listing the project groups held by a window.
pub struct Sidebar {
    multi_workspace: WeakEntity<MultiWorkspace>,
    width: Option<Pixels>,
    focus_handle: FocusHandle,
    selection: Option<usize>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl Sidebar {
    pub fn new(
        multi_workspace: Entity<MultiWorkspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![cx.subscribe_in(
            &multi_workspace,
            window,
            |_, _, _: &MultiWorkspaceEvent, _, cx| cx.notify(),
        )];
        Self {
            multi_workspace: multi_workspace.downgrade(),
            width: None,
            focus_handle: cx.focus_handle(),
            selection: None,
            _subscriptions: subscriptions,
        }
    }

    fn project_rows(&self, cx: &App) -> Vec<ProjectRow> {
        let Some(multi_workspace) = self.multi_workspace.upgrade() else {
            return Vec::new();
        };
        let multi_workspace = multi_workspace.read(cx);
        let active_key = multi_workspace.workspace().read(cx).project_group_key(cx);
        let keys = multi_workspace.project_group_keys();

        let mut paths: Vec<PathBuf> = keys
            .iter()
            .flat_map(|key| key.path_list().paths().iter().cloned())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        let details = util::disambiguate::compute_disambiguation_details(&paths, |path, detail| {
            project::path_suffix(path, detail)
        });
        let path_details: HashMap<PathBuf, usize> = paths.into_iter().zip(details).collect();

        keys.into_iter()
            .map(|key| ProjectRow {
                label: key.display_name(&path_details),
                is_active: key == active_key,
                key,
            })
            .collect()
    }

    fn activate_project(
        &mut self,
        key: &ProjectGroupKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(multi_workspace) = self.multi_workspace.upgrade() else {
            return;
        };
        let workspace = {
            let multi_workspace = multi_workspace.read(cx);
            multi_workspace
                .last_active_workspace_for_group(key, cx)
                .or_else(|| multi_workspace.workspace_for_paths(key.path_list(), key.host(), cx))
        };
        if let Some(workspace) = workspace {
            multi_workspace.update(cx, |multi_workspace, cx| {
                multi_workspace.activate(workspace, None, window, cx);
            });
            return;
        }

        let path_list = key.path_list().clone();
        let host = key.host().cloned();
        let provisional_key = Some(key.clone());
        let active_workspace = multi_workspace.read(cx).workspace().clone();
        let modal_workspace = active_workspace.clone();
        let task = multi_workspace.update(cx, |multi_workspace, cx| {
            multi_workspace.find_or_create_workspace(
                path_list,
                host,
                provisional_key,
                |options, window, cx| connect_remote(active_workspace, options, window, cx),
                None,
                OpenMode::Activate,
                None,
                window,
                cx,
            )
        });
        cx.spawn_in(window, async move |_this, cx| {
            let result = task.await;
            remote_connection::dismiss_connection_modal(&modal_workspace, cx);
            result?;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    }

    fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        let count = self.project_rows(cx).len();
        if count == 0 {
            return;
        }
        self.selection = Some(match self.selection {
            Some(index) if index + 1 < count => index + 1,
            _ => 0,
        });
        cx.notify();
    }

    fn select_previous(
        &mut self,
        _: &SelectPrevious,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.project_rows(cx).len();
        if count == 0 {
            return;
        }
        self.selection = Some(match self.selection {
            Some(index) if index > 0 && index < count => index - 1,
            _ => count - 1,
        });
        cx.notify();
    }

    fn select_first(&mut self, _: &SelectFirst, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.project_rows(cx).is_empty() {
            self.selection = Some(0);
            cx.notify();
        }
    }

    fn select_last(&mut self, _: &SelectLast, _window: &mut Window, cx: &mut Context<Self>) {
        let count = self.project_rows(cx).len();
        if count > 0 {
            self.selection = Some(count - 1);
            cx.notify();
        }
    }

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self
            .selection
            .and_then(|index| self.project_rows(cx).into_iter().nth(index))
        else {
            return;
        };
        self.activate_project(&row.key, window, cx);
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        self.selection = None;
        if let Some(multi_workspace) = self.multi_workspace.upgrade() {
            multi_workspace.update(cx, |multi_workspace, cx| {
                multi_workspace.focus_active_workspace(window, cx);
            });
        }
        cx.notify();
    }

    fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let SidebarWindowControls {
            traffic_lights,
            left: left_window_controls,
            right: right_window_controls,
        } = SidebarWindowControls::new(SidebarSide::Left, window, cx);
        let title_bar_visible = TitleBarSettings::is_title_bar_visible(window, cx);
        let header_height = if title_bar_visible {
            platform_title_bar_height(window)
        } else {
            Tab::container_height(cx)
        };
        let multi_workspace = self.multi_workspace.clone();

        h_flex()
            .flex_none()
            .h(header_height)
            .map(|header| {
                if !title_bar_visible {
                    return header.mt_px();
                }
                match window.window_decorations() {
                    Decorations::Client { .. } => apply_title_bar_insets(
                        header,
                        left_window_controls,
                        right_window_controls,
                        false,
                    ),
                    Decorations::Server => header.mt_px().pb_px(),
                }
            })
            .when(left_window_controls, |this| {
                this.children(platform_title_bar::render_left_window_controls(
                    cx.button_layout(),
                    Box::new(CloseWindow),
                    window,
                ))
            })
            .map(|this| {
                if traffic_lights {
                    this.pl(px(ui::utils::TRAFFIC_LIGHT_PADDING))
                } else if !left_window_controls {
                    this.pl_2()
                } else {
                    this
                }
            })
            .when(!right_window_controls, |this| this.pr_1())
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().colors().border)
            .child(
                Label::new("Projects")
                    .size(LabelSize::Small)
                    .color(Color::Muted),
            )
            .child(div().flex_1())
            .child(
                div()
                    .debug_selector(|| "workspace-sidebar-close".into())
                    .child(
                        IconButton::new("close-workspace-sidebar", IconName::Close)
                            .icon_size(IconSize::Small)
                            .aria_label("Close project switcher")
                            .tooltip(|_, cx| {
                                Tooltip::for_action(
                                    "Close Project Switcher",
                                    &ToggleWorkspaceSidebar,
                                    cx,
                                )
                            })
                            // The multi-workspace reads this sidebar while closing, so
                            // the handler must not hold a lease on it.
                            .on_click(move |_, window, cx| {
                                multi_workspace
                                    .update(cx, |multi_workspace, cx| {
                                        multi_workspace.close_sidebar(window, cx);
                                    })
                                    .log_err();
                            }),
                    ),
            )
            .when(right_window_controls, |this| {
                this.children(platform_title_bar::render_right_window_controls(
                    cx.button_layout(),
                    Box::new(CloseWindow),
                    window,
                ))
            })
    }

    fn render_project_row(
        &self,
        index: usize,
        row: ProjectRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ProjectRow {
            key,
            label,
            is_active,
        } = row;
        let icon = if key.host().is_some() {
            IconName::Server
        } else {
            IconName::Folder
        };
        let multi_workspace = self.multi_workspace.clone();
        let remove_key = key.clone();

        let row = ListItem::new(("workspace-sidebar-project", index))
            .aria_role(Role::ListItem)
            .aria_label(label.clone())
            .spacing(ListItemSpacing::Dense)
            .rounded()
            .toggle_state(is_active)
            .focused(self.selection == Some(index))
            .start_slot(Icon::new(icon).size(IconSize::Small).color(Color::Muted))
            .child(Label::new(label).size(LabelSize::Small).truncate())
            .end_slot(
                div()
                    .debug_selector(move || format!("workspace-sidebar-close-project-{index}"))
                    .child(
                        IconButton::new(
                            ("close-workspace-sidebar-project", index),
                            IconName::Close,
                        )
                        .icon_size(IconSize::XSmall)
                        .aria_label("Close project")
                        .tooltip(Tooltip::text("Close Project"))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            multi_workspace
                                .update(cx, |multi_workspace, cx| {
                                    multi_workspace
                                        .remove_project_group(&remove_key, window, cx)
                                        .detach_and_log_err(cx);
                                })
                                .log_err();
                        }),
                    ),
            )
            .show_end_slot_on_hover()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selection = Some(index);
                this.activate_project(&key, window, cx);
            }));

        div()
            .debug_selector(move || format!("workspace-sidebar-project-{index}"))
            .child(row)
            .into_any_element()
    }

    fn render_footer(&self, cx: &App) -> impl IntoElement {
        h_flex()
            .flex_none()
            .p_1()
            .border_t_1()
            .border_color(cx.theme().colors().border)
            .child(
                Button::new("workspace-sidebar-open-project", "Open Project…")
                    .start_icon(
                        Icon::new(IconName::FolderOpen)
                            .size(IconSize::Small)
                            .color(Color::Muted),
                    )
                    .label_size(LabelSize::Small)
                    .full_width()
                    .on_click(|_, window, cx| {
                        window.dispatch_action(
                            Open {
                                create_new_window: Some(false),
                            }
                            .boxed_clone(),
                            cx,
                        );
                    }),
            )
    }
}

/// Shows a [`remote_connection::RemoteConnectionModal`] on the given workspace
/// and establishes a remote connection for
/// [`MultiWorkspace::find_or_create_workspace`].
fn connect_remote(
    modal_workspace: Entity<Workspace>,
    connection_options: RemoteConnectionOptions,
    window: &mut Window,
    cx: &mut Context<MultiWorkspace>,
) -> gpui::Task<anyhow::Result<Option<Entity<remote::RemoteClient>>>> {
    remote_connection::connect_with_modal(&modal_workspace, connection_options, window, cx)
}

impl WorkspaceSidebar for Sidebar {
    fn width(&self, _cx: &App) -> Pixels {
        self.width.unwrap_or(DEFAULT_WIDTH)
    }

    fn set_width(&mut self, width: Option<Pixels>, cx: &mut Context<Self>) {
        self.width = width.map(|width| width.clamp(MIN_WIDTH, MAX_WIDTH));
        cx.notify();
    }

    fn has_notifications(&self, _cx: &App) -> bool {
        false
    }

    fn side(&self, _cx: &App) -> SidebarSide {
        SidebarSide::Left
    }

    fn prepare_for_focus(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.selection = self.project_rows(cx).iter().position(|row| row.is_active);
        cx.notify();
    }

    fn cycle_project(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.project_rows(cx);
        if rows.is_empty() {
            return;
        }
        let next = match rows.iter().position(|row| row.is_active) {
            Some(index) if forward => (index + 1) % rows.len(),
            Some(index) => (index + rows.len() - 1) % rows.len(),
            None => 0,
        };
        if let Some(row) = rows.get(next) {
            self.activate_project(&row.key, window, cx);
        }
    }

    fn serialized_state(&self, _cx: &App) -> Option<String> {
        serde_json::to_string(&SerializedSidebar {
            width: self.width.map(f32::from),
        })
        .log_err()
    }

    fn restore_serialized_state(
        &mut self,
        state: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(serialized) = serde_json::from_str::<SerializedSidebar>(state).log_err() {
            self.width = serialized
                .width
                .map(|width| px(width).clamp(MIN_WIDTH, MAX_WIDTH));
        }
        cx.notify();
    }
}

impl gpui::EventEmitter<SidebarEvent> for Sidebar {}

impl Focusable for Sidebar {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui_font = theme_settings::setup_ui_font(window, cx);
        let colors = cx.theme().colors();
        let background = colors.background.blend(colors.panel_background);
        let border = colors.border;
        let width = self.width(cx);
        let rows = self.project_rows(cx);
        let has_rows = !rows.is_empty();

        let mut key_context = KeyContext::new_with_defaults(cx.platform_info().os);
        key_context.add("WorkspaceSidebar");
        key_context.add("menu");

        v_flex()
            .id("workspace-sidebar")
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            .role(Role::Navigation)
            .aria_label("Projects")
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .font(ui_font)
            .map(|el| match window.window_decorations() {
                Decorations::Server => el.h_full().w(width),
                // With client-side decorations the sidebar owns the window's left
                // corners, and is stretched 1px over the window border on untiled
                // edges so its rounded background lines up with the window shape.
                Decorations::Client { tiling, .. } => el
                    .absolute()
                    .top(if tiling.top { px(0.) } else { px(-1.) })
                    .bottom(if tiling.bottom { px(0.) } else { px(-1.) })
                    .when(!tiling.top, |el| el.pt_px())
                    .when(!tiling.bottom, |el| el.pb_px())
                    .right(px(0.))
                    .left(if tiling.left { px(0.) } else { px(-1.) })
                    .when(!tiling.left, |el| el.pl(px(1.)))
                    .when(!(tiling.top || tiling.left), |el| {
                        el.rounded_tl(CLIENT_SIDE_DECORATION_ROUNDING)
                    })
                    .when(!(tiling.bottom || tiling.left), |el| {
                        el.rounded_bl(CLIENT_SIDE_DECORATION_ROUNDING)
                    }),
            })
            .bg(background)
            .border_r_1()
            .border_color(border)
            .child(self.render_header(window, cx))
            .child(
                v_flex()
                    .id("workspace-sidebar-projects")
                    .role(Role::List)
                    .aria_label("Open projects")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_1()
                    .gap_px()
                    .when(!has_rows, |this| {
                        this.child(
                            div().p_2().child(
                                Label::new("No open projects")
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            ),
                        )
                    })
                    .children(
                        rows.into_iter()
                            .enumerate()
                            .map(|(index, row)| self.render_project_row(index, row, cx)),
                    ),
            )
            .child(self.render_footer(cx))
    }
}

pub fn dump_workspace_info(
    workspace: &mut Workspace,
    _: &DumpWorkspaceInfo,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    use std::fmt::Write;

    let mut output = String::new();
    let this_entity = cx.entity();

    let multi_workspace = workspace.multi_workspace().and_then(|weak| weak.upgrade());
    let workspaces: Vec<gpui::Entity<Workspace>> = match &multi_workspace {
        Some(mw) => mw.read(cx).workspaces().cloned().collect(),
        None => vec![this_entity.clone()],
    };
    let active_workspace = multi_workspace
        .as_ref()
        .map(|mw| mw.read(cx).workspace().clone());

    writeln!(output, "MultiWorkspace: {} workspace(s)", workspaces.len()).ok();

    if let Some(mw) = &multi_workspace {
        let keys: Vec<_> = mw.read(cx).project_group_keys();
        writeln!(output, "Project group keys ({}):", keys.len()).ok();
        for key in keys {
            writeln!(output, "  - {key:?}").ok();
        }
    }

    writeln!(output).ok();

    for (index, ws) in workspaces.iter().enumerate() {
        let is_active = active_workspace.as_ref() == Some(ws);
        writeln!(
            output,
            "--- Workspace {index}{} ---",
            if is_active { " (active)" } else { "" }
        )
        .ok();

        // project_group_key_for_workspace internally reads the workspace,
        // so we can only call it for workspaces other than this_entity
        // (which is already being updated).
        if let Some(mw) = &multi_workspace {
            if *ws == this_entity {
                let workspace_key = workspace.project_group_key(cx);
                writeln!(output, "ProjectGroupKey: {workspace_key:?}").ok();
            } else {
                let effective_key = mw.read(cx).project_group_key_for_workspace(ws, cx);
                let workspace_key = ws.read(cx).project_group_key(cx);
                if effective_key != workspace_key {
                    writeln!(
                        output,
                        "ProjectGroupKey (multi_workspace): {effective_key:?}"
                    )
                    .ok();
                    writeln!(
                        output,
                        "ProjectGroupKey (workspace, DISAGREES): {workspace_key:?}"
                    )
                    .ok();
                } else {
                    writeln!(output, "ProjectGroupKey: {effective_key:?}").ok();
                }
            }
        } else {
            let workspace_key = workspace.project_group_key(cx);
            writeln!(output, "ProjectGroupKey: {workspace_key:?}").ok();
        }

        // The action handler is already inside an update on `this_entity`,
        // so we must avoid a nested read/update on that same entity.
        if *ws == this_entity {
            dump_single_workspace(workspace, &mut output, cx);
        } else {
            ws.read_with(cx, |ws, cx| {
                dump_single_workspace(ws, &mut output, cx);
            });
        }
    }

    let project = workspace.project().clone();
    cx.spawn_in(window, async move |_this, cx| {
        let buffer = project
            .update(cx, |project, cx| project.create_buffer(None, false, cx))
            .await?;

        buffer.update(cx, |buffer, cx| {
            buffer.set_text(output, cx);
        });

        let buffer = cx.new(|cx| {
            editor::MultiBuffer::singleton(buffer, cx).with_title("Workspace Info".into())
        });

        _this.update_in(cx, |workspace, window, cx| {
            workspace.add_item_to_active_pane(
                Box::new(cx.new(|cx| {
                    let mut editor =
                        editor::Editor::for_multibuffer(buffer, Some(project.clone()), window, cx);
                    editor.set_read_only(true);
                    editor.set_should_serialize(false, cx);
                    editor.set_breadcrumb_header("Workspace Info".into());
                    editor
                })),
                None,
                true,
                window,
                cx,
            );
        })
    })
    .detach_and_log_err(cx);
}

fn dump_single_workspace(workspace: &Workspace, output: &mut String, cx: &gpui::App) {
    use std::fmt::Write;

    let workspace_db_id = workspace.database_id();
    match workspace_db_id {
        Some(id) => writeln!(output, "Workspace DB ID: {id:?}").ok(),
        None => writeln!(output, "Workspace DB ID: (none)").ok(),
    };

    let project = workspace.project().read(cx);

    let repos: Vec<_> = project
        .repositories(cx)
        .values()
        .map(|repo| repo.read(cx).snapshot())
        .collect();

    writeln!(output, "Worktrees:").ok();
    for worktree in project.worktrees(cx) {
        let worktree = worktree.read(cx);
        let abs_path = worktree.abs_path();
        let visible = worktree.is_visible();

        let repo_info = repos
            .iter()
            .find(|snapshot| abs_path.starts_with(&*snapshot.work_directory_abs_path));

        let is_linked = repo_info.map(|s| s.is_linked_worktree()).unwrap_or(false);
        let main_worktree_path = repo_info.and_then(|s| s.main_worktree_abs_path());
        let branch = repo_info.and_then(|s| s.branch.as_ref().map(|b| b.ref_name.clone()));

        write!(output, "  - {}", abs_path.display()).ok();
        if !visible {
            write!(output, " (hidden)").ok();
        }
        if let Some(branch) = &branch {
            write!(output, " [branch: {branch}]").ok();
        }
        if is_linked {
            if let Some(main_worktree_path) = main_worktree_path {
                write!(
                    output,
                    " [linked worktree -> {}]",
                    main_worktree_path.display()
                )
                .ok();
            } else {
                write!(output, " [linked worktree]").ok();
            }
        }
        writeln!(output).ok();
    }

    writeln!(output).ok();
}

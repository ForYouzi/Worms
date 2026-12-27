use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{
    App, AppContext as _, ClipboardItem, Context, FocusHandle, Focusable, FontWeight, Image,
    ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, PlatformDisplay, Render,
    ScrollHandle, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Task,
    TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, div, img, point, px, size,
};
use release_channel::{AppCommitSha, AppVersion, ReleaseChannel};
use settings::Settings as _;
use theme_settings::ThemeSettings;
use ui::{
    Chip, Divider, Navigable, NavigableEntry, TintColor, Tooltip, WithScrollbar as _, prelude::*,
};
use util::{ResultExt as _, paths::PathExt as _};
use workspace::{MultiWorkspace, with_active_or_new_workspace};

const REPOSITORY_URL: &str = "https://github.com/ForYouzi/Worms";
const COPIED_FEEDBACK: Duration = Duration::from_secs(2);

struct PendingAboutWindow;

impl gpui::Global for PendingAboutWindow {}

/// Opens the About window, or focuses the one that is already open.
pub fn open(cx: &mut App) {
    if let Some(existing) = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<AboutWindow>())
    {
        existing
            .update(cx, |about, window, cx| {
                window.activate_window();
                about.entry(Control::Close).focus_handle.focus(window, cx);
            })
            .log_err();
        return;
    }

    if cx.has_global::<PendingAboutWindow>() {
        return;
    }
    cx.set_global(PendingAboutWindow);

    let display = cx.active_display();
    let window_size = window_size(display.as_ref(), cx);
    let display_id = display.map(|display| display.id());

    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("About Worms".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(12.))),
        }),
        window_bounds: Some(WindowBounds::centered(display_id, window_size, cx)),
        display_id,
        is_resizable: false,
        is_minimizable: false,
        kind: WindowKind::Floating,
        app_id: Some(ReleaseChannel::global(cx).app_id().to_owned()),
        ..Default::default()
    };
    let os_version = cx.background_spawn(async { client::telemetry::os_version() });
    cx.spawn(async move |cx| {
        let os_version = os_version.await;
        let result = cx
            .open_window(options, move |window, cx| {
                let about = cx.new(|cx| AboutWindow::new(os_version, cx));
                let focus_handle = about.focus_handle(cx);
                window.activate_window();
                focus_handle.focus(window, cx);
                about
            })
            .await;
        cx.update(|cx| {
            cx.remove_global::<PendingAboutWindow>();
        });
        result.map(|_| ())
    })
    .detach_and_log_err(cx);
}

/// Grows with the interface font so the layout keeps its proportions, up to the display.
fn window_size(display: Option<&Rc<dyn PlatformDisplay>>, cx: &App) -> Size<Pixels> {
    let scale = f32::from(ThemeSettings::get_global(cx).ui_font_size(cx)) / 13.;
    let limit = display
        .map(|display| display.visible_bounds().size)
        .unwrap_or(size(px(1024.), px(768.)));
    size(
        px(580. * scale).min(limit.width * 0.9),
        px(396. * scale).min(limit.height * 0.9),
    )
}

fn icon(release_channel: ReleaseChannel) -> Arc<Image> {
    let bytes = match release_channel {
        ReleaseChannel::Dev => include_bytes!("../../resources/app-icon-dev.png").as_slice(),
        ReleaseChannel::Nightly => {
            include_bytes!("../../resources/app-icon-nightly.png").as_slice()
        }
        ReleaseChannel::Preview => {
            include_bytes!("../../resources/app-icon-preview.png").as_slice()
        }
        ReleaseChannel::Stable => include_bytes!("../../resources/app-icon.png").as_slice(),
    };

    Arc::new(Image::from_bytes(ImageFormat::PNG, bytes.to_vec()))
}

/// Everything in the window that takes keyboard focus, in tab order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Reveal(usize),
    Documentation,
    ReleaseNotes,
    ReportIssue,
    Repository,
    Licenses,
    CopyDetails,
    Close,
}

struct Location {
    label: &'static str,
    path: PathBuf,
}

struct AboutWindow {
    icon: Arc<Image>,
    release_channel: ReleaseChannel,
    version: SharedString,
    release_url: String,
    commit: SharedString,
    system: SharedString,
    locations: [Location; 4],
    /// Every detail in full, for support requests.
    details: String,
    controls: Vec<(Control, NavigableEntry)>,
    scroll_handle: ScrollHandle,
    copied: Option<Task<()>>,
    /// The interface font size this window was last sized for.
    font_size: Pixels,
}

impl AboutWindow {
    fn new(os_version: String, cx: &mut Context<Self>) -> Self {
        let release_channel = ReleaseChannel::global(cx);
        let full_version = AppVersion::global(cx);
        let commit = AppCommitSha::try_global(cx)
            .map(|sha| sha.full())
            .filter(|sha| !sha.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let os_name = client::telemetry::os_name(cx);
        let architecture = std::env::consts::ARCH;
        let locations = [
            ("Config", paths::config_dir()),
            ("Log", paths::log_file()),
            ("Data", paths::data_dir()),
            ("Extensions", paths::extensions_dir()),
        ]
        .map(|(label, path)| Location {
            label,
            path: path.clone(),
        });
        let [config, log, data, extensions] = &locations;
        let details = format!(
            "Worms {full_version}\n\
             Commit: {commit}\n\
             Channel: {}\n\
             OS: {os_name} {os_version}\n\
             Architecture: {architecture}\n\
             Config folder: {}\n\
             Log file: {}\n\
             Data folder: {}\n\
             Extensions folder: {}",
            release_channel.dev_name(),
            config.path.display(),
            log.path.display(),
            data.path.display(),
            extensions.path.display(),
        );

        let version = format!(
            "{}.{}.{}",
            full_version.major, full_version.minor, full_version.patch
        );
        // Only stable builds are sure to have a release of their own.
        let release_url = match release_channel {
            ReleaseChannel::Stable => format!("{REPOSITORY_URL}/releases/tag/v{version}"),
            _ => format!("{REPOSITORY_URL}/releases"),
        };

        let scroll_handle = ScrollHandle::new();
        let controls = (0..locations.len())
            .map(Control::Reveal)
            .chain([
                Control::Documentation,
                Control::ReleaseNotes,
                Control::ReportIssue,
                Control::Repository,
                Control::Licenses,
            ])
            .map(|control| (control, NavigableEntry::new(&scroll_handle, cx)))
            .chain(
                [Control::CopyDetails, Control::Close]
                    .map(|control| (control, NavigableEntry::focusable(cx))),
            )
            .collect();

        Self {
            icon: icon(release_channel),
            release_channel,
            version: version.into(),
            release_url,
            commit: commit.into(),
            system: format!("{os_name} {os_version} ({architecture})").into(),
            locations,
            details,
            controls,
            scroll_handle,
            copied: None,
            font_size: ThemeSettings::get_global(cx).ui_font_size(cx),
        }
    }

    fn entry(&self, control: Control) -> &NavigableEntry {
        let index = self
            .controls
            .iter()
            .position(|(candidate, _)| *candidate == control)
            .unwrap_or_default();
        &self.controls[index].1
    }

    fn activate(&mut self, control: Control, window: &mut Window, cx: &mut Context<Self>) {
        match control {
            Control::Reveal(index) => {
                if let Some(location) = self.locations.get(index) {
                    cx.reveal_path(&location.path);
                }
            }
            Control::Documentation => cx.open_url(super::DOCS_URL),
            Control::ReleaseNotes => cx.open_url(&self.release_url),
            Control::ReportIssue => cx.open_url(&format!("{REPOSITORY_URL}/issues")),
            Control::Repository => cx.open_url(REPOSITORY_URL),
            Control::Licenses => {
                // The licenses open in an editor window, which this one would cover. Name that
                // window, because the system may still report this one as active.
                let editor_window = cx
                    .windows()
                    .into_iter()
                    .find_map(|window| window.downcast::<MultiWorkspace>());
                window.remove_window();
                cx.defer(move |cx| match editor_window {
                    Some(editor_window) => {
                        editor_window
                            .update(cx, |multi_workspace, window, cx| {
                                window.activate_window();
                                multi_workspace
                                    .workspace()
                                    .clone()
                                    .update(cx, |workspace, cx| {
                                        super::open_licenses(workspace, window, cx)
                                    });
                            })
                            .log_err();
                    }
                    None => with_active_or_new_workspace(cx, super::open_licenses),
                });
            }
            Control::CopyDetails => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.details.clone()));
                self.copied = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(COPIED_FEEDBACK).await;
                    this.update(cx, |this, cx| {
                        this.copied = None;
                        cx.notify();
                    })
                    .log_err();
                }));
                cx.notify();
            }
            Control::Close => window.remove_window(),
        }
    }

    /// Wraps a control so that keyboard focus, Enter and clicks all reach [`Self::activate`].
    fn focusable(
        &self,
        control: Control,
        child: impl IntoElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let entry = self.entry(control);
        let focused = entry.focus_handle.contains_focused(window, cx);
        div()
            .track_focus(&entry.focus_handle)
            .rounded_sm()
            .border_1()
            .border_color(if focused {
                cx.theme().colors().border_focused
            } else {
                gpui::transparent_black()
            })
            .on_action(cx.listener(move |this, _: &menu::Confirm, window, cx| {
                this.activate(control, window, cx)
            }))
            .child(child)
    }

    fn render_row(&self, label: &'static str) -> gpui::Div {
        h_flex().w_full().min_w_0().min_h(rems(1.85)).gap_2().child(
            div()
                .w(rems(7.))
                .flex_none()
                .child(Label::new(label).size(LabelSize::Small).color(Color::Muted)),
        )
    }

    fn render_header(&self) -> impl IntoElement {
        h_flex()
            .gap_4()
            .child(img(self.icon.clone()).size(rems(5.5)).flex_none())
            .child(
                v_flex()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Label::new("Worms").weight(FontWeight::BOLD))
                            .child(Label::new(self.version.clone()).color(Color::Muted))
                            .when(self.release_channel != ReleaseChannel::Stable, |this| {
                                this.child(
                                    Chip::new(ui::utils::capitalize(
                                        self.release_channel.dev_name(),
                                    ))
                                    .label_size(LabelSize::Small)
                                    .label_color(Color::Accent),
                                )
                            }),
                    )
                    .child(Label::new("A keyboard-first desktop text editor"))
                    .child(
                        Label::new("Forked from Zed · GPL-3.0-or-later")
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    ),
            )
    }

    fn render_build(&self) -> impl IntoElement {
        let commit = self.commit.clone();
        let short_commit: SharedString = commit.chars().take(7).collect::<String>().into();
        v_flex()
            .child(
                self.render_row("Commit").child(
                    div()
                        .id("commit")
                        .tooltip(Tooltip::text(commit))
                        .child(Label::new(short_commit)),
                ),
            )
            .child(
                self.render_row("System")
                    .child(Label::new(self.system.clone()).truncate()),
            )
    }

    fn render_location(
        &self,
        index: usize,
        location: &Location,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let control = Control::Reveal(index);
        let path = &location.path;
        let button = IconButton::new(("reveal", index), IconName::FolderOpen)
            .icon_size(IconSize::Medium)
            .icon_color(Color::Muted)
            .aria_label(format!("Show {} in the file manager", location.label))
            .tooltip(Tooltip::text(ui::utils::reveal_in_file_manager_label(
                false,
            )))
            .on_click(cx.listener(move |this, _, window, cx| this.activate(control, window, cx)));
        self.render_row(location.label)
            .id(("location", index))
            .anchor_scroll(self.entry(control).scroll_anchor.clone())
            .child(
                div()
                    .id(("path", index))
                    .flex_1()
                    .min_w_0()
                    .tooltip(Tooltip::text(path.display().to_string()))
                    .child(Label::new(display_path(path)).truncate_middle()),
            )
            .child(self.focusable(control, button, window, cx))
    }

    fn render_link(
        &self,
        label: &'static str,
        control: Control,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = Button::new(label, label)
            .style(ButtonStyle::Subtle)
            .label_size(LabelSize::Small)
            .color(Color::Accent)
            .on_click(cx.listener(move |this, _, window, cx| this.activate(control, window, cx)));
        self.focusable(control, button, window, cx)
            .id(label)
            .anchor_scroll(self.entry(control).scroll_anchor.clone())
    }

    fn render_footer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let copy = Button::new(
            "copy",
            if self.copied.is_some() {
                "Copied"
            } else {
                "Copy Details"
            },
        )
        .width(rems(9.))
        .size(ButtonSize::Medium)
        .style(ButtonStyle::Outlined)
        .on_click(
            cx.listener(|this, _, window, cx| this.activate(Control::CopyDetails, window, cx)),
        );
        let close = Button::new("close", "Close")
            .width(rems(6.5))
            .size(ButtonSize::Medium)
            .style(ButtonStyle::Tinted(TintColor::Accent))
            .color(Color::Accent)
            .on_click(cx.listener(|this, _, window, cx| this.activate(Control::Close, window, cx)));
        h_flex()
            .flex_none()
            .justify_end()
            .gap_2()
            .child(self.focusable(Control::CopyDetails, copy, window, cx))
            .child(self.focusable(Control::Close, close, window, cx))
    }
}

/// Shortens the home folder, which the full path in the tooltip still shows.
fn display_path(path: &Path) -> String {
    path.compact().display().to_string()
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui_font = theme_settings::setup_ui_font(window, cx);
        let font_size = ThemeSettings::get_global(cx).ui_font_size(cx);
        if self.font_size != font_size {
            self.font_size = font_size;
            cx.defer_in(window, |_, window, cx| {
                window.resize(window_size(window.display(cx).as_ref(), cx));
            });
        }

        let locations = self
            .locations
            .iter()
            .enumerate()
            .map(|(index, location)| {
                self.render_location(index, location, window, cx)
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let links = [
            ("Documentation", Control::Documentation),
            ("Release Notes", Control::ReleaseNotes),
            ("Report Issue", Control::ReportIssue),
            ("Repository", Control::Repository),
            ("Licenses", Control::Licenses),
        ]
        .map(|(label, control)| {
            self.render_link(label, control, window, cx)
                .into_any_element()
        });

        let content = v_flex()
            .id("about-window")
            .key_context("AboutWindow")
            .on_action(cx.listener(|_, _: &menu::Cancel, window, _| window.remove_window()))
            .size_full()
            .font(ui_font)
            .text_ui(cx)
            .bg(cx.theme().colors().editor_background)
            .text_color(cx.theme().colors().text)
            .px_6()
            .pb_4()
            .pt_4()
            .when(cfg!(target_os = "macos"), |this| this.pt_12())
            .gap_3()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("about-content")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .gap_3()
                            .child(self.render_header())
                            .child(Divider::horizontal())
                            .child(self.render_build())
                            .child(Divider::horizontal())
                            .child(v_flex().children(locations))
                            .child(Divider::horizontal())
                            .child(h_flex().flex_wrap().gap_2().ml_neg_1().children(links)),
                    )
                    .vertical_scrollbar_for(&self.scroll_handle, window, cx),
            )
            .child(self.render_footer(window, cx))
            .into_any_element();

        self.controls
            .iter()
            .fold(Navigable::new(content), |navigable, (_, entry)| {
                navigable.entry(entry.clone())
            })
    }
}

impl Focusable for AboutWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.entry(Control::Close).focus_handle.clone()
    }
}

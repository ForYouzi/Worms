use std::cmp::Ordering;

use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, PathBuilder, Point, Stateful, black, point, white,
};
use gpui_util::ResultExt as _;
use smallvec::SmallVec;

use crate::prelude::*;
use crate::utils::calculate_contrast_ratio;

fn contrasting_ink(fill: Hsla) -> Hsla {
    if calculate_contrast_ratio(black(), fill) >= calculate_contrast_ratio(white(), fill) {
        black()
    } else {
        white()
    }
}

fn active_palette(colors: &theme::ThemeColors) -> (Hsla, Hsla) {
    let bar = colors.tab_bar_background.alpha(1.);
    let fill = [colors.tab_active_background, colors.text_accent]
        .map(|color| color.alpha(1.))
        .into_iter()
        .find(|&color| calculate_contrast_ratio(color, bar) >= 3.)
        .unwrap_or_else(|| contrasting_ink(bar));
    let ink = if bar.l <= 0.15 && calculate_contrast_ratio(bar, fill) >= 4.5 {
        bar
    } else {
        contrasting_ink(fill)
    };
    (fill, ink)
}

fn inactive_fills(colors: &theme::ThemeColors) -> (Hsla, Hsla) {
    let bar = colors.tab_bar_background.alpha(1.);
    // Reserve 3:1 and above for the selected tab. Composite translucent theme
    // colors first so the contrast checks use what actually gets painted.
    let distinct = |fill| (1.1..3.).contains(&calculate_contrast_ratio(fill, bar));
    let tint = contrasting_ink(bar);
    let subtle = bar.blend(tint.alpha(0.08));
    let stronger = bar.blend(tint.alpha(0.16));
    for fill in [bar.blend(colors.tab_inactive_background), subtle, stronger] {
        if !distinct(fill) {
            continue;
        }
        // Labels and icons don't change on hover. Reject a hover color that
        // crosses the threshold where even black or white would be unreadable.
        let ink = contrasting_ink(fill);
        let theme_hover = fill.blend(colors.ghost_element_hover);
        let alternatives = [0.08, 0.16, 0.24, 0.32, 0.4]
            .into_iter()
            .flat_map(|amount| {
                [ink, contrasting_ink(ink)].map(|tint| fill.blend(tint.alpha(amount)))
            });
        if let Some(hover) = std::iter::once(theme_hover)
            .chain(alternatives)
            .find(|&hover| {
                distinct(hover)
                    && calculate_contrast_ratio(hover, fill) >= 1.1
                    && calculate_contrast_ratio(hover, ink) >= 4.5
            })
        {
            return (fill, hover);
        }
    }
    (subtle, stronger)
}

fn inactive_ink(preferred: Hsla, fill: Hsla, hover: Hsla) -> Hsla {
    let readable = |ink| {
        [fill, hover]
            .into_iter()
            .all(|surface| calculate_contrast_ratio(ink, surface) >= 4.5)
    };
    let preferred = preferred.alpha(1.);
    if readable(preferred) {
        return preferred;
    }
    // Lift a low-contrast status tint toward the readable extreme, retaining
    // its hue instead of making all file and Git status colors identical.
    let ink = contrasting_ink(fill);
    (1..10)
        .map(|step| preferred.blend(ink.alpha(step as f32 / 10.)))
        .find(|&candidate| readable(candidate))
        .unwrap_or(ink)
}

/// Space between wrapped tab rows, split evenly above and below each shape.
const TAB_ROW_GAP: Pixels = px(6.);

fn tab_dimensions(tab_height: Pixels) -> (Pixels, Pixels) {
    let height = (tab_height - TAB_ROW_GAP).max(px(1.));
    (height, height * 4. / 9.)
}

fn tab_shape(bounds: Bounds<Pixels>) -> [Point<Pixels>; 4] {
    let (height, shift) = tab_dimensions(bounds.size.height);
    let shift = shift.min(bounds.size.width / 2.);
    let top = bounds.center().y - height / 2.;
    [
        point(bounds.left() + shift, top),
        point(bounds.right(), top),
        point(bounds.right() - shift, top + height),
        point(bounds.left(), top + height),
    ]
}

/// The position of a [`Tab`] within a list of tabs.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum TabPosition {
    /// The tab is first in the list.
    First,

    /// The tab is in the middle of the list (i.e., it is not the first or last tab).
    ///
    /// The [`Ordering`] is where this tab is positioned with respect to the selected tab.
    Middle(Ordering),

    /// The tab is last in the list.
    Last,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum TabCloseSide {
    Start,
    End,
}

#[derive(IntoElement, RegisterComponent)]
pub struct Tab {
    div: Stateful<Div>,
    selected: bool,
    close_side: TabCloseSide,
    wrapped: bool,
    start_slot: Option<AnyElement>,
    end_slot: Option<AnyElement>,
    children: SmallVec<[AnyElement; 2]>,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            div: div()
                .id(id.clone())
                .debug_selector(|| format!("TAB-{}", id)),
            selected: false,
            close_side: TabCloseSide::End,
            wrapped: false,
            start_slot: None,
            end_slot: None,
            children: SmallVec::new(),
        }
    }

    /// Kept for compatibility. Tab decorations no longer depend on list position.
    pub fn position(self, _position: TabPosition) -> Self {
        self
    }

    pub fn close_side(mut self, close_side: TabCloseSide) -> Self {
        self.close_side = close_side;
        self
    }

    /// Constrains the tab to the row width in a wrapping [`TabBar`](crate::TabBar).
    pub fn wrapped(mut self, wrapped: bool) -> Self {
        self.wrapped = wrapped;
        self
    }

    pub fn start_slot<E: IntoElement>(mut self, element: impl Into<Option<E>>) -> Self {
        self.start_slot = element.into().map(IntoElement::into_any_element);
        self
    }

    pub fn end_slot<E: IntoElement>(mut self, element: impl Into<Option<E>>) -> Self {
        self.end_slot = element.into().map(IntoElement::into_any_element);
        self
    }

    /// The selected tab's opaque (fill, ink) pair, shared with its labels and controls.
    pub fn active_colors(cx: &App) -> (Hsla, Hsla) {
        active_palette(cx.theme().colors())
    }

    /// Opaque idle and hover fills, also used behind diagnostic marks.
    pub fn inactive_backgrounds(cx: &App) -> (Hsla, Hsla) {
        inactive_fills(cx.theme().colors())
    }

    /// Keep a semantic color when it is readable on both inactive fills.
    pub fn inactive_color(color: Color, cx: &App) -> Color {
        let (fill, hover) = Self::inactive_backgrounds(cx);
        Color::Custom(inactive_ink(color.color(cx), fill, hover))
    }

    pub fn content_height(cx: &App) -> Pixels {
        Self::container_height(cx) - px(1.)
    }

    /// One tab row: the slanted shape plus the gap that separates rows.
    pub fn container_height(cx: &App) -> Pixels {
        (DynamicSpacing::Base32.px(cx) * 0.70).round() + TAB_ROW_GAP
    }
}

impl InteractiveElement for Tab {
    fn interactivity(&mut self) -> &mut gpui::Interactivity {
        self.div.interactivity()
    }
}

impl StatefulInteractiveElement for Tab {}

impl Toggleable for Tab {
    fn toggle_state(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

impl ParentElement for Tab {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for Tab {
    #[allow(refining_impl_trait)]
    fn render(self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let action_size = IconSize::Small.square(window, cx);
        let colors = cx.theme().colors();
        let height = Tab::container_height(cx);
        let (_, cap_width) = tab_dimensions(height);
        let (fill, hover, text_color) = if self.selected {
            let (fill, ink) = Self::active_colors(cx);
            (fill, fill, ink)
        } else {
            let (fill, hover) = inactive_fills(colors);
            (fill, hover, inactive_ink(colors.text, fill, hover))
        };

        let start_slot = h_flex()
            .flex_none()
            .size(px(12.))
            .justify_center()
            .children(self.start_slot);
        let end_slot = h_flex()
            .flex_none()
            .size(action_size)
            .justify_center()
            .children(self.end_slot);
        let (start_slot, end_slot) = match self.close_side {
            TabCloseSide::End => (start_slot, end_slot),
            TabCloseSide::Start => (end_slot, start_slot),
        };

        self.div
            .relative()
            .h(height)
            .bg(colors.tab_bar_background)
            // Let GPUI resolve hover on the original rectangular hitbox. The
            // canvas inherits this paint color; the content resets its own ink.
            .text_color(fill)
            .when(!self.selected, |this| {
                this.hover(|style| style.text_color(hover))
            })
            .when(self.wrapped, |this| this.max_w_full().overflow_hidden())
            .cursor_pointer()
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    |bounds, _, window, _| {
                        let mut builder = PathBuilder::fill();
                        builder.add_polygon(&tab_shape(bounds), true);
                        if let Some(path) = builder.build().log_err() {
                            window.paint_path(path, window.text_style().color);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                h_flex()
                    .group("")
                    .relative()
                    .h_full()
                    .px(cap_width + DynamicSpacing::Base04.px(cx))
                    .gap(DynamicSpacing::Base04.rems(cx))
                    .text_color(text_color)
                    .child(start_slot)
                    .children(self.children)
                    .child(end_slot),
            )
    }
}

impl Component for Tab {
    fn scope() -> ComponentScope {
        ComponentScope::Navigation
    }

    fn description() -> &'static str {
        "A tab component that can be used in a tabbed interface, \
        supporting different positions and states."
    }

    fn preview(_window: &mut Window, _cx: &mut App) -> AnyElement {
        v_flex()
            .gap_6()
            .children(vec![example_group_with_title(
                "Variations",
                vec![
                    single_example(
                        "Default",
                        Tab::new("default").child("Default Tab").into_any_element(),
                    ),
                    single_example(
                        "Selected",
                        Tab::new("selected")
                            .toggle_state(true)
                            .child("Selected Tab")
                            .into_any_element(),
                    ),
                    single_example(
                        "First",
                        Tab::new("first")
                            .position(TabPosition::First)
                            .child("First Tab")
                            .into_any_element(),
                    ),
                    single_example(
                        "Middle",
                        Tab::new("middle")
                            .position(TabPosition::Middle(Ordering::Equal))
                            .child("Middle Tab")
                            .into_any_element(),
                    ),
                    single_example(
                        "Last",
                        Tab::new("last")
                            .position(TabPosition::Last)
                            .child("Last Tab")
                            .into_any_element(),
                    ),
                ],
            )])
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IconButtonShape, Indicator};
    use gpui::{Background, Modifiers, TestAppContext, rgb, size};

    #[test]
    fn tab_shape_leaves_a_six_pixel_row_gap_and_keeps_parallel_slashes() {
        for height in [px(24.), px(26.), px(30.)] {
            let bounds = Bounds::new(point(px(15.), px(9.)), size(px(168.), height));
            let shape = height - px(6.);
            let shift = shape * 4. / 9.;
            let top = px(9.) + px(3.);
            assert_eq!(
                tab_shape(bounds),
                [
                    point(px(15.) + shift, top),
                    point(px(183.), top),
                    point(px(183.) - shift, top + shape),
                    point(px(15.), top + shape),
                ]
            );
        }
    }

    #[gpui::test]
    fn tab_rows_are_the_shape_height_plus_a_six_pixel_gap(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings = settings::SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            let shape = (DynamicSpacing::Base32.px(cx) * 0.70).round();
            assert_eq!(Tab::container_height(cx), shape + px(6.));
        });
    }

    #[test]
    fn active_palette_prefers_readable_theme_colors_and_handles_low_contrast() {
        let dark: Hsla = rgb(0x141516).into();
        let gold: Hsla = rgb(0xfcb626).into();
        let brown: Hsla = rgb(0x885300).into();
        let gray: Hsla = rgb(0x777777).into();
        for (bar, active, accent, expected) in [
            (dark, gold.alpha(0.4), white(), (gold, dark)),
            (white(), brown, black(), (brown, white())),
            (dark, dark, gold.alpha(0.2), (gold, dark)),
            (dark, dark, dark, (white(), dark)),
            (white(), white(), white(), (black(), white())),
            (dark, gray, gold, (gray, black())),
        ] {
            let colors = theme::ThemeColors {
                tab_bar_background: bar,
                tab_active_background: active,
                text_accent: accent,
                ..theme::ThemeColors::dark()
            };
            let (fill, ink) = active_palette(&colors);
            assert_eq!((fill, ink), expected);
            assert!(calculate_contrast_ratio(fill, bar) >= 3.);
            assert!(calculate_contrast_ratio(ink, fill) >= 4.5);
        }
    }

    #[test]
    fn inactive_tabs_keep_readable_ink_on_distinct_idle_and_hover_fills() {
        for (bar, proposed) in [
            (0x141617, 0x242323),
            (0xf9f5d7, 0xf2e5bc),
            (0x000000, 0x000000),
            (0xffffff, 0xfefefe),
            (0x777777, 0x777777),
            (0x555555, 0x757575),
            (0x000000, 0xffffff),
        ] {
            let bar: Hsla = rgb(bar).into();
            let proposed: Hsla = rgb(proposed).into();
            let colors = theme::ThemeColors {
                tab_bar_background: bar,
                tab_inactive_background: proposed,
                ghost_element_hover: proposed,
                ..theme::ThemeColors::dark()
            };
            let (fill, hover) = inactive_fills(&colors);
            let active = active_palette(&colors).0;
            if (1.1..3.).contains(&calculate_contrast_ratio(proposed, bar)) {
                assert_eq!(fill, proposed);
            }
            assert!(calculate_contrast_ratio(fill, hover) >= 1.1);
            for surface in [fill, hover] {
                let contrast = calculate_contrast_ratio(surface, bar);
                assert!(contrast >= 1.1 && contrast < calculate_contrast_ratio(active, bar));
                for preferred in [fill, bar, white().alpha(0.2), colors.text_muted] {
                    let ink = inactive_ink(preferred, fill, hover);
                    assert!(calculate_contrast_ratio(surface.blend(ink), surface) >= 4.5);
                }
            }
        }
    }

    #[test]
    fn hover_never_competes_with_selection_at_the_ink_crossover() {
        let colors = theme::ThemeColors {
            tab_bar_background: rgb(0x2e2e2e).into(),
            tab_inactive_background: rgb(0x767676).into(),
            ghost_element_hover: rgb(0x767676).into(),
            ..theme::ThemeColors::dark()
        };
        let (fill, hover) = inactive_fills(&colors);
        assert!(calculate_contrast_ratio(hover, colors.tab_bar_background) < 3.);
        assert!(calculate_contrast_ratio(hover, fill) >= 1.1);
    }

    struct Tabs {
        wrapped: bool,
        side: TabCloseSide,
    }

    impl Render for Tabs {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            theme_settings::setup_ui_font(window, cx);
            let tab = |ix: usize, icon| {
                let action = IconButton::new("action", icon)
                    .shape(IconButtonShape::Square)
                    .size(ButtonSize::None)
                    .icon_size(IconSize::Small);
                Tab::new(ix)
                    .wrapped(self.wrapped)
                    .close_side(self.side)
                    .toggle_state(ix == 0)
                    .start_slot::<Indicator>(Indicator::dot())
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            |bounds, _, window, _| {
                                window.paint_quad(gpui::fill(bounds, window.text_style().color));
                            },
                        )
                        .w(px(80.))
                        .h(px(1.)),
                    )
                    .end_slot(action)
            };
            h_flex()
                .child(tab(0, IconName::Close))
                .child(tab(1, IconName::Pin))
        }
    }

    #[gpui::test]
    fn hover_keeps_both_slots_inside_the_slants_in_both_layouts(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings = settings::SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            theme_settings::adjust_ui_font_size(cx, |_| px(13.));
        });

        use TabCloseSide::{End, Start};
        for (side, scale) in [(Start, 1.), (Start, 2.), (End, 1.), (End, 2.)] {
            let mut geometry = None;
            for wrapped in [false, true] {
                let (_, cx) = cx.add_window_view(|window, _| {
                    window.set_scale_factor(scale);
                    Tabs { wrapped, side }
                });
                let selected = cx.debug_bounds("TAB-0").expect("selected tab");
                let inactive = cx.debug_bounds("TAB-1").expect("inactive tab");
                assert_eq!(selected.size, inactive.size);
                assert_eq!(
                    selected.size.height,
                    cx.update(|_, cx| Tab::container_height(cx))
                );
                for hovered in [selected, inactive] {
                    cx.simulate_mouse_move(hovered.center(), None, Modifiers::default());
                    let close = cx.debug_bounds("ICON-Close").expect("close");
                    let pin = cx.debug_bounds("ICON-Pin").expect("pin");
                    cx.update(|window, cx| {
                        let colors = cx.theme().colors();
                        let (fill, ink) = Tab::active_colors(cx);
                        assert!(calculate_contrast_ratio(fill, colors.tab_bar_background) >= 3.);
                        assert!(calculate_contrast_ratio(ink, fill) >= 4.5);
                        let quads = window.painted_quads();
                        // The thin canvas in each content slot paints its inherited label ink.
                        let (idle, hover) = Tab::inactive_backgrounds(cx);
                        let primary = inactive_ink(colors.text, idle, hover);
                        assert!(
                            quads.iter().any(|quad| {
                                quad.bounds.size.width == px(80.).scale(scale)
                                    && inactive.scale(scale).contains(&quad.bounds.center())
                                    && quad.background == Background::from(primary)
                            }),
                            "inactive tabs must inherit the primary label color"
                        );
                        for (tab, action) in [(selected, close), (inactive, pin)] {
                            let [left, _, right, _] = tab_shape(tab);
                            let dot = quads
                                .iter()
                                .find(|quad| {
                                    quad.corner_radii != Default::default()
                                        && quad.background == Background::from(colors.text)
                                        && tab.scale(scale).contains(&quad.bounds.center())
                                })
                                .expect("dirty dot")
                                .bounds
                                .map(|value| px(value.0 / scale));
                            let (leading, trailing) = match side {
                                TabCloseSide::Start => (action, dot),
                                TabCloseSide::End => (dot, action),
                            };
                            assert!(leading.left() >= left.x + px(2.));
                            assert!(trailing.right() <= right.x - px(2.));
                            let slots = (
                                tab.size,
                                action.origin - tab.origin,
                                dot.center() - tab.origin,
                            );
                            assert_eq!(*geometry.get_or_insert(slots), slots);
                            // Neither the idle nor hovered fill should paint the slanted corners.
                            assert!(
                                quads.iter().all(|quad| {
                                    quad.bounds != window.pixel_snap_bounds(tab).scale(scale)
                                        || quad.background
                                            == Background::from(colors.tab_bar_background)
                                }),
                                "tab hover must not paint a rectangular highlight"
                            );
                        }
                    });
                }
            }
        }
    }
}

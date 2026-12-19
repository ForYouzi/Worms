use std::cmp::Ordering;

use gpui::{AnyElement, IntoElement, Stateful};
use smallvec::SmallVec;

use crate::prelude::*;

const START_TAB_SLOT_SIZE: Pixels = px(12.);
const END_TAB_SLOT_SIZE: Pixels = px(14.);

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

    pub fn content_height(cx: &App) -> Pixels {
        DynamicSpacing::Base32.px(cx) - px(1.)
    }

    pub fn container_height(cx: &App) -> Pixels {
        DynamicSpacing::Base32.px(cx)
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
    fn render(self, _: &mut Window, cx: &mut App) -> Stateful<Div> {
        let colors = cx.theme().colors();
        let height = Tab::container_height(cx);
        let (text_color, background, decoration) = if self.selected {
            (
                colors.text,
                colors
                    .tab_active_background
                    .blend(colors.text_accent.opacity(0.1)),
                div()
                    .absolute()
                    .left(px(1.))
                    .top(px(4.))
                    .bottom(px(4.))
                    .w(px(3.))
                    .bg(colors.text_accent),
            )
        } else {
            (
                colors.text_muted,
                colors.tab_inactive_background,
                div()
                    .absolute()
                    .right_0()
                    .top((height - px(14.)) / 2.)
                    .w_px()
                    .h(px(14.))
                    .bg(colors.border.opacity(0.8)),
            )
        };

        let (start_slot, end_slot) = {
            let start_slot = h_flex()
                .size(START_TAB_SLOT_SIZE)
                // Wrapped tabs lack the leading pixel of padding. Offset only the
                // indicator so it clears the rail without shifting the label.
                .when(
                    self.wrapped && self.close_side == TabCloseSide::End,
                    |slot| slot.relative().left(px(1.)),
                )
                .justify_center()
                .children(self.start_slot);

            let end_slot = h_flex()
                .size(END_TAB_SLOT_SIZE)
                .justify_center()
                .children(self.end_slot);

            match self.close_side {
                TabCloseSide::End => (start_slot, end_slot),
                TabCloseSide::Start => (end_slot, start_slot),
            }
        };

        self.div
            .relative()
            .h(height)
            .bg(background)
            .when(!self.selected, |this| {
                this.hover(|style| style.bg(colors.ghost_element_hover))
            })
            // Reserve the former border space without moving the slots or label.
            .pr_px()
            .pb_px()
            .when(!self.wrapped, |this| this.pl_px())
            .when(self.wrapped, |this| this.max_w_full().overflow_hidden())
            .cursor_pointer()
            .child(decoration)
            .child(
                h_flex()
                    .group("")
                    .relative()
                    .h(Tab::content_height(cx))
                    .px(DynamicSpacing::Base04.px(cx))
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
    use crate::Indicator;
    use gpui::{Background, Bounds, Hsla, Modifiers, TestAppContext, point, size};

    struct Tabs {
        wrapped: bool,
    }

    impl Render for Tabs {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            theme_settings::setup_ui_font(window, cx);
            h_flex()
                .child(
                    Tab::new(0)
                        .wrapped(self.wrapped)
                        .toggle_state(true)
                        .start_slot::<Indicator>(Indicator::dot()),
                )
                .child(
                    Tab::new(1)
                        .wrapped(self.wrapped)
                        .position(TabPosition::Last),
                )
        }
    }

    #[gpui::test]
    fn tab_rail_and_separator_survive_hover_in_both_layouts(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings = settings::SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            theme_settings::adjust_ui_font_size(cx, |_| px(13.));
        });

        for (wrapped, scale) in [(false, 1.), (false, 2.), (true, 1.), (true, 2.)] {
            let (_, cx) = cx.add_window_view(|window, _| {
                window.set_scale_factor(scale);
                Tabs { wrapped }
            });
            let selected = cx.debug_bounds("TAB-0").expect("selected tab");
            let inactive = cx.debug_bounds("TAB-1").expect("inactive tab");
            let rail = Bounds::new(
                selected.origin + point(px(1.), px(4.)),
                size(px(3.), selected.size.height - px(8.)),
            );
            let separator = Bounds::new(
                point(inactive.right() - px(1.), inactive.center().y - px(7.)),
                size(px(1.), px(14.)),
            );

            for hovered in [selected, inactive] {
                cx.simulate_mouse_move(hovered.center(), None, Modifiers::default());
                cx.update(|window, cx| {
                    let colors = cx.theme().colors();
                    let quads = window.painted_quads();
                    let assert_fill = |bounds: Bounds<Pixels>, color: Hsla| {
                        let expected = window
                            .pixel_snap_bounds(bounds)
                            .scale(window.scale_factor());
                        assert!(
                            quads.iter().any(|quad| {
                                quad.bounds == expected
                                    && quad.background == Background::from(color)
                            }),
                            "missing {color:?} at {bounds:?} (wrapped: {wrapped})"
                        );
                    };
                    assert_fill(rail, colors.text_accent);
                    let dot_left = quads
                        .iter()
                        .filter(|quad| quad.corner_radii != Default::default())
                        .map(|quad| quad.bounds.left())
                        .min()
                        .expect("dirty dot");
                    assert!(dot_left >= (rail.right() + px(3.)).scale(window.scale_factor()));
                    assert_fill(separator, colors.border.opacity(0.8));
                    assert_fill(
                        selected,
                        colors
                            .tab_active_background
                            .blend(colors.text_accent.opacity(0.1)),
                    );
                    assert_fill(
                        inactive,
                        if hovered == inactive {
                            colors.ghost_element_hover
                        } else {
                            colors.tab_inactive_background
                        },
                    );
                });
            }
        }
    }
}

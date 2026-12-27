use crate::prelude::*;
use gpui::{
    AnyElement, App, Font, FontWeight, IntoElement, ParentElement, Rems, RenderOnce, SharedString,
    Styled, Window, div, rems,
};
use theme::{ActiveTheme, TextCategory};

use crate::Color;

/// Extends [`gpui::Styled`] with typography-related styling methods.
pub trait StyledTypography: Styled + Sized {
    /// Sets the font family to the buffer font.
    fn font_buffer(self, cx: &App) -> Self {
        set_font(self, theme::theme_settings(cx).buffer_font(cx))
    }

    /// Sets the font family to the UI font.
    fn font_ui(self, cx: &App) -> Self {
        set_font(self, theme::theme_settings(cx).ui_font(cx))
    }

    /// Sets the text size using a [`TextSize`].
    fn text_ui_size(self, size: TextSize, cx: &App) -> Self {
        self.text_size(size.rems(cx))
    }

    /// The large size for UI text.
    ///
    /// `1rem`, equal to `ui_font_size`. No interface text is larger than the configured size,
    /// so titles stand out by weight.
    ///
    /// Use `text_ui` for regular-sized text.
    fn text_ui_lg(self, cx: &App) -> Self {
        self.text_size(TextSize::Large.rems(cx))
    }

    /// The default size for UI text.
    ///
    /// `1rem`, equal to `ui_font_size`.
    ///
    /// Use `text_ui_sm` for smaller text.
    fn text_ui(self, cx: &App) -> Self {
        self.text_size(TextSize::default().rems(cx))
    }

    /// The small size for UI text.
    ///
    /// `text_sizes.small` of `ui_font_size`, `12px` by default.
    ///
    /// Use `text_ui` for regular-sized text.
    fn text_ui_sm(self, cx: &App) -> Self {
        self.text_size(TextSize::Small.rems(cx))
    }

    /// The extra small size for UI text.
    ///
    /// `text_sizes.extra_small` of `ui_font_size`, `10px` by default.
    ///
    /// Use `text_ui` for regular-sized text.
    fn text_ui_xs(self, cx: &App) -> Self {
        self.text_size(TextSize::XSmall.rems(cx))
    }

    /// The font size for buffer text.
    ///
    /// Retrieves the default font size, or the user's custom font size if set.
    ///
    /// This should only be used for text that is displayed in a buffer,
    /// or other places that text needs to match the user's buffer font size.
    fn text_buffer(self, cx: &App) -> Self {
        let settings = theme::theme_settings(cx);
        self.text_size(settings.buffer_font_size(cx))
    }
}

impl<E: Styled> StyledTypography for E {}

/// Applies everything the user configured for `font`, leaving italics to the caller.
fn set_font<E: Styled>(mut element: E, font: &Font) -> E {
    let style = element.text_style();
    style.font_family = Some(font.family.clone());
    style.font_features = Some(font.features.clone());
    style.font_fallbacks = font.fallbacks.clone();
    style.font_weight = Some(font.weight);
    element
}

/// Returns the size of a text category, in rems of its font size.
pub fn text_rems(category: TextCategory, cx: &App) -> Rems {
    rems(theme::theme_settings(cx).text_scale(category, cx))
}

/// Returns the weight for titles, which are no larger than the text around them.
pub fn title_weight(cx: &App) -> FontWeight {
    let weight = theme::theme_settings(cx).ui_font(cx).weight;
    FontWeight(weight.0.max(FontWeight::SEMIBOLD.0))
}

/// A utility for getting the size of various semantic text sizes.
#[derive(Debug, Default, Clone)]
pub enum TextSize {
    /// The default size for UI text.
    ///
    /// `1rem`, equal to `ui_font_size`.
    #[default]
    Default,
    /// The large size for UI text.
    ///
    /// `1rem`, equal to `ui_font_size`. No interface text is larger than the configured size,
    /// so titles stand out by weight.
    Large,

    /// The small size for UI text.
    ///
    /// `text_sizes.small` of `ui_font_size`, `12px` by default.
    Small,

    /// The extra small size for UI text.
    ///
    /// `text_sizes.extra_small` of `ui_font_size`, `10px` by default.
    XSmall,

    /// Keyboard shortcuts beside commands and buttons.
    ///
    /// `text_sizes.shortcuts` of `ui_font_size`, `12px` by default.
    Shortcut,

    /// The `ui_font_size` set by the user.
    Ui,
    /// The `buffer_font_size` set by the user.
    Editor,
    // TODO: The terminal settings will need to be passed to
    // ThemeSettings before we can enable this.
    //// The `terminal.font_size` set by the user.
    // Terminal,
}

impl TextSize {
    /// Returns the text size in rems.
    pub fn rems(self, cx: &App) -> Rems {
        match self {
            Self::Large | Self::Default | Self::Ui => rems(1.),
            Self::Small => text_rems(TextCategory::Small, cx),
            Self::XSmall => text_rems(TextCategory::ExtraSmall, cx),
            Self::Shortcut => text_rems(TextCategory::Shortcuts, cx),
            Self::Editor => {
                let settings = theme::theme_settings(cx);
                rems(settings.buffer_font_size(cx) / settings.ui_font_size(cx))
            }
        }
    }

    pub fn pixels(self, cx: &App) -> Pixels {
        self.rems(cx) * theme::theme_settings(cx).ui_font_size(cx)
    }
}

#[cfg(test)]
#[gpui::test]
fn desktop_type_scale_follows_zoom(cx: &mut App) {
    settings::init(cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    for (size, expected) in [
        (TextSize::Small.rems(cx), 12.),
        (TextSize::Default.rems(cx), 13.),
        (TextSize::Large.rems(cx), 13.),
        (HeadlineSize::XLarge.rems(), 13.),
    ] {
        for zoom in [1., 2.] {
            assert_eq!((size * px(13. * zoom)).round(), px(expected * zoom));
        }
    }
}

#[cfg(test)]
#[gpui::test]
fn text_helpers_use_the_whole_configured_font(cx: &mut App) {
    use gpui::UpdateGlobal as _;

    settings::init(cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    settings::SettingsStore::update_global(cx, |store, cx| {
        store
            .set_user_settings(
                r#"{
                    "ui_font_weight": 300,
                    "ui_font_fallbacks": ["UI Fallback"],
                    "buffer_font_weight": 600,
                    "buffer_font_fallbacks": ["Buffer Fallback"],
                    "buffer_font_features": { "calt": false }
                }"#,
                cx,
            )
            .expect("settings should parse");
    });

    let settings = theme::theme_settings(cx);
    for (mut element, font) in [
        (div().font_buffer(cx), settings.buffer_font(cx)),
        (div().font_ui(cx), settings.ui_font(cx)),
    ] {
        let style = element.text_style();
        assert_eq!(style.font_family.as_ref(), Some(&font.family));
        assert_eq!(style.font_weight, Some(font.weight));
        assert_eq!(style.font_features.as_ref(), Some(&font.features));
        assert_eq!(style.font_fallbacks, font.fallbacks);
        assert_eq!(style.font_style, None, "callers may choose italics");
    }
}

#[cfg(test)]
#[gpui::test]
fn text_sizes_follow_their_settings_and_never_exceed_the_font_size(cx: &mut App) {
    use gpui::UpdateGlobal as _;

    settings::init(cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    assert_eq!(text_rems(TextCategory::TabPaths, cx), rems(1.));
    assert_eq!(text_rems(TextCategory::FileHeaders, cx), rems(1.));

    settings::SettingsStore::update_global(cx, |store, cx| {
        store
            .set_user_settings(
                r#"{ "text_sizes": { "small": 80, "extra_small": 10, "shortcuts": 250 } }"#,
                cx,
            )
            .expect("settings should parse");
    });
    assert_eq!(TextSize::Small.rems(cx), rems(0.8));
    assert_eq!(TextSize::XSmall.rems(cx), rems(0.5), "at least 50%");
    assert_eq!(TextSize::Shortcut.rems(cx), rems(1.), "at most 100%");
    assert_eq!(
        text_rems(TextCategory::CodeLens, cx),
        rems(0.9),
        "categories that are not set keep their defaults"
    );
}

/// The size of a [`Headline`] element.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone, Copy, Default)]
pub enum HeadlineSize {
    XSmall,
    Small,
    #[default]
    Medium,
    Large,
    XLarge,
}

impl HeadlineSize {
    /// Returns the headline size in rems.
    ///
    /// Every size is the configured `ui_font_size`: headlines stand out by weight.
    pub fn rems(self) -> Rems {
        rems(1.)
    }

    /// Returns the line height for the headline size.
    pub fn line_height(self) -> Rems {
        rems(1.6)
    }
}

/// A headline element, used to emphasize some text and
/// create a visual hierarchy.
#[derive(IntoElement, RegisterComponent)]
pub struct Headline {
    size: HeadlineSize,
    text: SharedString,
    color: Color,
}

impl RenderOnce for Headline {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui_font = theme::theme_settings(cx).ui_font(cx).clone();

        div()
            .font(ui_font)
            .font_weight(title_weight(cx))
            .line_height(self.size.line_height())
            .text_size(self.size.rems())
            .text_color(cx.theme().colors().text)
            .child(self.text)
    }
}

impl Headline {
    /// Create a new headline element.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            size: HeadlineSize::default(),
            text: text.into(),
            color: Color::default(),
        }
    }

    /// Set the size of the headline.
    pub fn size(mut self, size: HeadlineSize) -> Self {
        self.size = size;
        self
    }

    /// Set the color of the headline.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

impl Component for Headline {
    fn scope() -> ComponentScope {
        ComponentScope::Typography
    }

    fn description() -> &'static str {
        "A headline element used to emphasize text and create visual hierarchy in the UI."
    }

    fn preview(_window: &mut Window, _cx: &mut App) -> AnyElement {
        v_flex()
            .gap_1()
            .children(vec![
                single_example(
                    "XLarge",
                    Headline::new("XLarge Headline")
                        .size(HeadlineSize::XLarge)
                        .into_any_element(),
                ),
                single_example(
                    "Large",
                    Headline::new("Large Headline")
                        .size(HeadlineSize::Large)
                        .into_any_element(),
                ),
                single_example(
                    "Medium (Default)",
                    Headline::new("Medium Headline").into_any_element(),
                ),
                single_example(
                    "Small",
                    Headline::new("Small Headline")
                        .size(HeadlineSize::Small)
                        .into_any_element(),
                ),
                single_example(
                    "XSmall",
                    Headline::new("XSmall Headline")
                        .size(HeadlineSize::XSmall)
                        .into_any_element(),
                ),
            ])
            .into_any_element()
    }
}

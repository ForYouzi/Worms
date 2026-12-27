#![deny(missing_docs)]

//! # Theme Settings
//!
//! This crate provides theme settings integration for Zed,
//! bridging the theme system with the settings infrastructure.

mod schema;
mod settings;

use std::sync::Arc;

use ::settings::{IntoGpui, Settings, SettingsStore};
use anyhow::{Context as _, Result};
use gpui::{App, Font, HighlightStyle, Pixels, Refineable, ScrollDelta, px};
use gpui_util::ResultExt;
use theme::{
    AccentColors, Appearance, AppearanceContent, DEFAULT_DARK_THEME, DEFAULT_ICON_THEME_NAME,
    GlobalTheme, LoadThemes, PlayerColor, PlayerColors, StatusColors, SyntaxTheme,
    SystemAppearance, SystemColors, Theme, ThemeColors, ThemeFamily, ThemeRegistry,
    ThemeSettingsProvider, ThemeStyles, default_color_scales, try_parse_color,
};

pub use crate::schema::{
    FontStyleContent, FontWeightContent, HighlightStyleContent, StatusColorsContent,
    ThemeColorsContent, ThemeContent, ThemeFamilyContent, ThemeStyleContent,
    WindowBackgroundContent, status_colors_refinement, syntax_overrides, theme_colors_refinement,
};
use crate::settings::adjust_buffer_font_size;
pub use crate::settings::{
    AgentBufferFontSize, AgentUiFontSize, BufferLineHeight, FontFamilyName,
    GitCommitBufferFontSize, IconThemeName, IconThemeSelection, MarkdownPreviewFontSize,
    ThemeAppearanceMode, ThemeName, ThemeSelection, ThemeSettings, adjust_agent_buffer_font_size,
    adjust_agent_ui_font_size, adjust_git_commit_buffer_font_size,
    adjust_markdown_preview_font_size, adjust_ui_font_size, adjusted_font_size, appearance_to_mode,
    buffer_line_height_from_settings, clamp_font_size, default_theme,
    observe_buffer_font_size_adjustment, reset_agent_buffer_font_size, reset_agent_ui_font_size,
    reset_buffer_font_size, reset_git_commit_buffer_font_size, reset_markdown_preview_font_size,
    reset_ui_font_size, set_icon_theme, set_mode, set_theme, setup_ui_font,
};
pub use theme::UiDensity;

struct ThemeSettingsProviderImpl;

impl ThemeSettingsProvider for ThemeSettingsProviderImpl {
    fn ui_font<'a>(&'a self, cx: &'a App) -> &'a Font {
        &ThemeSettings::get_global(cx).ui_font
    }

    fn buffer_font<'a>(&'a self, cx: &'a App) -> &'a Font {
        &ThemeSettings::get_global(cx).buffer_font
    }

    fn ui_font_size(&self, cx: &App) -> Pixels {
        ThemeSettings::get_global(cx).ui_font_size(cx)
    }

    fn buffer_font_size(&self, cx: &App) -> Pixels {
        ThemeSettings::get_global(cx).buffer_font_size(cx)
    }

    fn text_scale(&self, category: theme::TextCategory, cx: &App) -> f32 {
        ThemeSettings::get_global(cx).text_sizes.scale(category)
    }

    fn ui_density(&self, cx: &App) -> UiDensity {
        ThemeSettings::get_global(cx).ui_density
    }
}

/// Initialize the theme system with settings integration.
///
/// This is the full initialization for the application. It calls [`theme::init`]
/// and then wires up settings observation for theme/font changes.
pub fn init(themes_to_load: LoadThemes, cx: &mut App) {
    let load_user_themes = matches!(&themes_to_load, LoadThemes::All(_));

    theme::init(themes_to_load, cx);
    theme::set_theme_settings_provider(Box::new(ThemeSettingsProviderImpl), cx);

    if load_user_themes {
        let registry = ThemeRegistry::global(cx);
        load_bundled_themes(&registry);
    }

    let theme = configured_theme(cx);
    let icon_theme = configured_icon_theme(cx);
    GlobalTheme::update_theme(cx, theme);
    GlobalTheme::update_icon_theme(cx, icon_theme);

    let settings = ThemeSettings::get_global(cx);

    let mut prev_buffer_font_size_settings = settings.buffer_font_size_settings();
    let mut prev_ui_font_size_settings = settings.ui_font_size_settings();
    let mut prev_agent_ui_font_size_settings = settings.agent_ui_font_size_settings();
    let mut prev_agent_buffer_font_size_settings = settings.agent_buffer_font_size_settings();
    let mut prev_git_commit_buffer_font_size_settings =
        settings.git_commit_buffer_font_size_settings();
    let mut prev_markdown_preview_font_size_settings =
        settings.markdown_preview_font_size_settings();
    let mut prev_theme_name = settings.theme.name(SystemAppearance::global(cx).0);
    let mut prev_icon_theme_name = settings.icon_theme.name(SystemAppearance::global(cx).0);
    let mut prev_theme_overrides = (
        settings.experimental_theme_overrides.clone(),
        settings.theme_overrides.clone(),
    );

    cx.observe_global::<SettingsStore>(move |cx| {
        let settings = ThemeSettings::get_global(cx);

        let buffer_font_size_settings = settings.buffer_font_size_settings();
        let ui_font_size_settings = settings.ui_font_size_settings();
        let agent_ui_font_size_settings = settings.agent_ui_font_size_settings();
        let agent_buffer_font_size_settings = settings.agent_buffer_font_size_settings();
        let git_commit_buffer_font_size_settings = settings.git_commit_buffer_font_size_settings();
        let markdown_preview_font_size_settings = settings.markdown_preview_font_size_settings();
        let theme_name = settings.theme.name(SystemAppearance::global(cx).0);
        let icon_theme_name = settings.icon_theme.name(SystemAppearance::global(cx).0);
        let theme_overrides = (
            settings.experimental_theme_overrides.clone(),
            settings.theme_overrides.clone(),
        );

        if buffer_font_size_settings != prev_buffer_font_size_settings {
            prev_buffer_font_size_settings = buffer_font_size_settings;
            reset_buffer_font_size(cx);
        }

        if ui_font_size_settings != prev_ui_font_size_settings {
            prev_ui_font_size_settings = ui_font_size_settings;
            reset_ui_font_size(cx);
        }

        if agent_ui_font_size_settings != prev_agent_ui_font_size_settings {
            prev_agent_ui_font_size_settings = agent_ui_font_size_settings;
            reset_agent_ui_font_size(cx);
        }

        if agent_buffer_font_size_settings != prev_agent_buffer_font_size_settings {
            prev_agent_buffer_font_size_settings = agent_buffer_font_size_settings;
            reset_agent_buffer_font_size(cx);
        }

        if git_commit_buffer_font_size_settings != prev_git_commit_buffer_font_size_settings {
            prev_git_commit_buffer_font_size_settings = git_commit_buffer_font_size_settings;
            reset_git_commit_buffer_font_size(cx);
        }

        if markdown_preview_font_size_settings != prev_markdown_preview_font_size_settings {
            prev_markdown_preview_font_size_settings = markdown_preview_font_size_settings;
            reset_markdown_preview_font_size(cx);
        }

        if theme_name != prev_theme_name || theme_overrides != prev_theme_overrides {
            prev_theme_name = theme_name;
            prev_theme_overrides = theme_overrides;
            reload_theme(cx);
        }

        if icon_theme_name != prev_icon_theme_name {
            prev_icon_theme_name = icon_theme_name;
            reload_icon_theme(cx);
        }
    })
    .detach();
}

fn configured_theme(cx: &mut App) -> Arc<Theme> {
    let themes = ThemeRegistry::default_global(cx);
    let theme_settings = ThemeSettings::get_global(cx);
    let system_appearance = SystemAppearance::global(cx);

    let theme_name = theme_settings.theme.name(*system_appearance);

    let theme = match themes.get(&theme_name.0) {
        Ok(theme) => theme,
        Err(err) => {
            if themes.extensions_loaded() {
                log::error!("{err}");
            }
            themes
                .get(default_theme(*system_appearance))
                .unwrap_or_else(|_| themes.get(DEFAULT_DARK_THEME).unwrap())
        }
    };
    theme_settings.apply_theme_overrides(theme)
}

fn configured_icon_theme(cx: &mut App) -> Arc<theme::IconTheme> {
    let themes = ThemeRegistry::default_global(cx);
    let theme_settings = ThemeSettings::get_global(cx);
    let system_appearance = SystemAppearance::global(cx);

    let icon_theme_name = theme_settings.icon_theme.name(*system_appearance);

    match themes.get_icon_theme(&icon_theme_name.0) {
        Ok(theme) => theme,
        Err(err) => {
            if themes.extensions_loaded() {
                log::error!("{err}");
            }
            themes.get_icon_theme(DEFAULT_ICON_THEME_NAME).unwrap()
        }
    }
}

/// Reloads the current theme from settings.
pub fn reload_theme(cx: &mut App) {
    let theme = configured_theme(cx);
    GlobalTheme::update_theme(cx, theme);
    cx.refresh_windows();
}

/// Reloads the current icon theme from settings.
pub fn reload_icon_theme(cx: &mut App) {
    let icon_theme = configured_icon_theme(cx);
    GlobalTheme::update_icon_theme(cx, icon_theme);
    cx.refresh_windows();
}

/// Loads the themes bundled with the Zed binary into the registry.
pub fn load_bundled_themes(registry: &ThemeRegistry) {
    let theme_paths = registry
        .assets()
        .list("themes/")
        .expect("failed to list theme assets")
        .into_iter()
        .filter(|path| path.ends_with(".json"));

    for path in theme_paths {
        let Some(theme) = registry.assets().load(&path).log_err().flatten() else {
            continue;
        };

        let Some(theme_family) = serde_json::from_slice(&theme)
            .with_context(|| format!("failed to parse theme at path \"{path}\""))
            .log_err()
        else {
            continue;
        };

        let refined = refine_theme_family(theme_family);
        registry.insert_theme_families([refined]);
    }
}

/// Loads a user theme from the given bytes into the registry.
pub fn load_user_theme(registry: &ThemeRegistry, bytes: &[u8]) -> Result<()> {
    let theme = deserialize_user_theme(bytes)?;
    let refined = refine_theme_family(theme);
    registry.insert_theme_families([refined]);
    Ok(())
}

/// Deserializes a user theme from the given bytes.
pub fn deserialize_user_theme(bytes: &[u8]) -> Result<ThemeFamilyContent> {
    let theme_family: ThemeFamilyContent = serde_json_lenient::from_slice(bytes)?;

    for theme in &theme_family.themes {
        if theme
            .style
            .colors
            .deprecated_scrollbar_thumb_background
            .is_some()
        {
            log::warn!(
                r#"Theme "{theme_name}" is using a deprecated style property: scrollbar_thumb.background. Use `scrollbar.thumb.background` instead."#,
                theme_name = theme.name
            )
        }
    }

    Ok(theme_family)
}

/// Refines a [`ThemeFamilyContent`] and its [`ThemeContent`]s into a [`ThemeFamily`].
pub fn refine_theme_family(theme_family_content: ThemeFamilyContent) -> ThemeFamily {
    let id = uuid::Uuid::new_v4().to_string();
    let name = theme_family_content.name.clone();
    let author = theme_family_content.author.clone();

    let themes: Vec<Theme> = theme_family_content
        .themes
        .iter()
        .map(|theme_content| refine_theme(theme_content))
        .collect();

    ThemeFamily {
        id,
        name: name.into(),
        author: author.into(),
        themes,
        scales: default_color_scales(),
    }
}

/// Refines a [`ThemeContent`] into a [`Theme`].
pub fn refine_theme(theme: &ThemeContent) -> Theme {
    let appearance = match theme.appearance {
        AppearanceContent::Light => Appearance::Light,
        AppearanceContent::Dark => Appearance::Dark,
    };

    let mut refined_status_colors = match theme.appearance {
        AppearanceContent::Light => StatusColors::light(),
        AppearanceContent::Dark => StatusColors::dark(),
    };
    let mut status_colors_refinement = status_colors_refinement(&theme.style.status);
    theme::apply_status_color_defaults(&mut status_colors_refinement);
    refined_status_colors.refine(&status_colors_refinement);

    let mut refined_player_colors = match theme.appearance {
        AppearanceContent::Light => PlayerColors::light(),
        AppearanceContent::Dark => PlayerColors::dark(),
    };
    merge_player_colors(&mut refined_player_colors, &theme.style.players);

    let mut refined_theme_colors = match theme.appearance {
        AppearanceContent::Light => ThemeColors::light(),
        AppearanceContent::Dark => ThemeColors::dark(),
    };
    let mut theme_colors_refinement = theme_colors_refinement(
        &theme.style.colors,
        &status_colors_refinement,
        theme.appearance == AppearanceContent::Light,
    );
    theme::apply_theme_color_defaults(&mut theme_colors_refinement, &refined_player_colors);
    refined_theme_colors.refine(&theme_colors_refinement);

    let mut refined_accent_colors = match theme.appearance {
        AppearanceContent::Light => AccentColors::light(),
        AppearanceContent::Dark => AccentColors::dark(),
    };
    merge_accent_colors(&mut refined_accent_colors, &theme.style.accents);

    let syntax_highlights = theme.style.syntax.iter().map(|(syntax_token, highlight)| {
        (
            syntax_token.clone(),
            HighlightStyle {
                color: highlight
                    .color
                    .as_ref()
                    .and_then(|color| try_parse_color(color).ok()),
                background_color: highlight
                    .background_color
                    .as_ref()
                    .and_then(|color| try_parse_color(color).ok()),
                font_style: highlight.font_style.map(|s| s.into_gpui()),
                font_weight: highlight.font_weight.map(|w| w.into_gpui()),
                ..Default::default()
            },
        )
    });
    let syntax_theme = Arc::new(SyntaxTheme::new(syntax_highlights));

    let window_background_appearance = theme
        .style
        .window_background_appearance
        .map(|w| w.into_gpui())
        .unwrap_or_default();

    Theme {
        id: uuid::Uuid::new_v4().to_string(),
        name: theme.name.clone().into(),
        appearance,
        styles: ThemeStyles {
            system: SystemColors::default(),
            window_background_appearance,
            accents: refined_accent_colors,
            colors: refined_theme_colors,
            status: refined_status_colors,
            player: refined_player_colors,
            syntax: syntax_theme,
        },
    }
}

/// Merges player color overrides into the given [`PlayerColors`].
pub fn merge_player_colors(
    player_colors: &mut PlayerColors,
    user_player_colors: &[::settings::PlayerColorContent],
) {
    if user_player_colors.is_empty() {
        return;
    }

    for (idx, player) in user_player_colors.iter().enumerate() {
        let cursor = player
            .cursor
            .as_ref()
            .and_then(|color| try_parse_color(color).ok());
        let background = player
            .background
            .as_ref()
            .and_then(|color| try_parse_color(color).ok());
        let selection = player
            .selection
            .as_ref()
            .and_then(|color| try_parse_color(color).ok());

        if let Some(player_color) = player_colors.0.get_mut(idx) {
            *player_color = PlayerColor {
                cursor: cursor.unwrap_or(player_color.cursor),
                background: background.unwrap_or(player_color.background),
                selection: selection.unwrap_or(player_color.selection),
            };
        } else {
            player_colors.0.push(PlayerColor {
                cursor: cursor.unwrap_or_default(),
                background: background.unwrap_or_default(),
                selection: selection.unwrap_or_default(),
            });
        }
    }
}

/// Merges accent color overrides into the given [`AccentColors`].
pub fn merge_accent_colors(
    accent_colors: &mut AccentColors,
    user_accent_colors: &[::settings::AccentContent],
) {
    if user_accent_colors.is_empty() {
        return;
    }

    let colors = user_accent_colors
        .iter()
        .filter_map(|accent_color| {
            accent_color
                .0
                .as_ref()
                .and_then(|color| try_parse_color(color).ok())
        })
        .collect::<Vec<_>>();

    if !colors.is_empty() {
        accent_colors.0 = Arc::from(colors);
    }
}

/// Increases or decreases the buffer font size based on the scroll delta,
/// without persisting the result in the settings.
/// This will be effective until the app is restarted.
pub fn adjust_buffer_font_size_for_scroll(delta: ScrollDelta, cx: &mut App) {
    let delta_y = match delta {
        ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
        ScrollDelta::Lines(lines) => lines.y,
    };

    if delta_y > 0.0 {
        increase_buffer_font_size(cx);
    } else if delta_y < 0.0 {
        decrease_buffer_font_size(cx);
    }
}

/// Increases the buffer font size by 1 pixel, without persisting the result in the settings.
/// This will be effective until the app is restarted.
pub fn increase_buffer_font_size(cx: &mut App) {
    adjust_buffer_font_size(cx, |size| size + px(1.0));
}

/// Decreases the buffer font size by 1 pixel, without persisting the result in the settings.
/// This will be effective until the app is restarted.
pub fn decrease_buffer_font_size(cx: &mut App) {
    adjust_buffer_font_size(cx, |size| size - px(1.0));
}

#[cfg(test)]
mod tests {
    use std::{borrow::Cow, sync::Arc};

    use ::settings::SettingsStore;
    use anyhow::{Context as _, Result, ensure};
    use gpui::{AssetSource, Hsla, Rgba, SharedString, TestAppContext, UpdateGlobal as _};
    use serde_json::Value;
    use theme::{Appearance, GlobalTheme, LoadThemes, Theme, ThemeRegistry, try_parse_color};

    use super::{ThemeFamilyContent, deserialize_user_theme, load_bundled_themes, load_user_theme};

    const APOLLO_ASSET_PATH: &str = "themes/apollo/apollo.json";
    const APOLLO_JSON: &str = include_str!("../../../assets/themes/apollo/apollo.json");

    const MINIMUM_TEXT_CONTRAST: f32 = 4.5;
    const MINIMUM_CONTROL_CONTRAST: f32 = 3.0;

    struct ApolloAssets;

    impl AssetSource for ApolloAssets {
        fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
            Ok((path == APOLLO_ASSET_PATH).then_some(Cow::Borrowed(APOLLO_JSON.as_bytes())))
        }

        fn list(&self, path: &str) -> Result<Vec<SharedString>> {
            if APOLLO_ASSET_PATH.starts_with(path) {
                Ok(vec![APOLLO_ASSET_PATH.into()])
            } else {
                Ok(Vec::new())
            }
        }
    }

    /// Upstream `apollo.json` and `apollo-light.json` palettes with Worms tab colors.
    struct ApolloPalette {
        name: &'static str,
        appearance: Appearance,
        canvas: &'static str,
        inactive_tab_fill: &'static str,
        active_tab_fill: &'static str,
        active_tab_ink: &'static str,
        text_primary: &'static str,
        text_secondary: &'static str,
        text_inactive: &'static str,
        text_bright: &'static str,
        accent: &'static str,
        danger: &'static str,
        success: &'static str,
        info: &'static str,
        magenta: &'static str,
        cyan: &'static str,
        terminal_selection: &'static str,
        ansi: [&'static str; 8],
        bright: [&'static str; 8],
    }

    const APOLLO_DARK: ApolloPalette = ApolloPalette {
        name: "Apollo Dark",
        appearance: Appearance::Dark,
        canvas: "#141617",
        inactive_tab_fill: "#242323",
        active_tab_fill: "#fab529",
        active_tab_ink: "#141617",
        text_primary: "#cfbc97",
        text_secondary: "#d5c4a1",
        // The official #928374 is only 4.47:1 on the #1d2021 surface, so inactive
        // interface text is lifted by one step per channel to reach 4.5:1.
        text_inactive: "#938475",
        text_bright: "#fbf1c7",
        accent: "#fabd2f",
        danger: "#fb4934",
        success: "#b8bb26",
        info: "#83a598",
        magenta: "#d3869b",
        cyan: "#8ec07c",
        terminal_selection: "#3c383680",
        ansi: [
            "#1d2021", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#d5c4a1",
        ],
        bright: [
            "#665c54", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#fbf1c7",
        ],
    };

    const APOLLO_LIGHT: ApolloPalette = ApolloPalette {
        name: "Apollo Light",
        appearance: Appearance::Light,
        canvas: "#f9f5d7",
        inactive_tab_fill: "#f2e5bc",
        active_tab_fill: "#8a5200",
        active_tab_ink: "#ffffff",
        text_primary: "#3c3836",
        text_secondary: "#504945",
        text_inactive: "#665c54",
        text_bright: "#282828",
        accent: "#8a5200",
        danger: "#9d0006",
        success: "#6b6700",
        info: "#076678",
        magenta: "#8f3f71",
        cyan: "#356b4d",
        terminal_selection: "#ebdbb2ff",
        ansi: [
            "#3c3836", "#9d0006", "#6b6700", "#8a5200", "#076678", "#8f3f71", "#356b4d", "#504945",
        ],
        bright: [
            "#665c54", "#9d0006", "#6b6700", "#8a5200", "#076678", "#8f3f71", "#356b4d", "#282828",
        ],
    };

    const APOLLO_PALETTES: [&ApolloPalette; 2] = [&APOLLO_DARK, &APOLLO_LIGHT];

    fn color(hex: &str) -> Result<Hsla> {
        try_parse_color(hex).with_context(|| format!("invalid color {hex}"))
    }

    fn load_apollo_theme(palette: &ApolloPalette) -> Result<Arc<Theme>> {
        let registry = ThemeRegistry::new(Box::new(ApolloAssets));
        load_bundled_themes(&registry);
        Ok(registry.get(palette.name)?)
    }

    fn raw_apollo_theme_style(name: &str) -> Result<Value> {
        let family: Value = serde_json::from_str(APOLLO_JSON)?;
        family["themes"]
            .as_array()
            .context("themes must be an array")?
            .iter()
            .find(|theme| theme["name"] == name)
            .map(|theme| theme["style"].clone())
            .with_context(|| format!("missing theme {name}"))
    }

    fn composite(foreground: Hsla, base: Hsla) -> Rgba {
        let foreground = Rgba::from(foreground);
        let base = Rgba::from(base);
        let blend = |top: f32, bottom: f32| foreground.a * top + (1. - foreground.a) * bottom;
        Rgba {
            r: blend(foreground.r, base.r),
            g: blend(foreground.g, base.g),
            b: blend(foreground.b, base.b),
            a: 1.,
        }
    }

    // WCAG 2 contrast ratio. The `ui` crate has the same helper, but it depends on
    // this crate, so it can't be used here.
    fn contrast_ratio(first: Rgba, second: Rgba) -> f32 {
        fn relative_luminance(color: Rgba) -> f32 {
            let linearize = |component: f32| {
                if component <= 0.03928 {
                    component / 12.92
                } else {
                    ((component + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linearize(color.r) + 0.7152 * linearize(color.g) + 0.0722 * linearize(color.b)
        }

        let first = relative_luminance(first);
        let second = relative_luminance(second);
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn apollo_family_loads_through_bundled_and_user_theme_loaders() -> Result<()> {
        let family: ThemeFamilyContent = serde_json::from_str(APOLLO_JSON)?;
        let user_family = deserialize_user_theme(APOLLO_JSON.as_bytes())?;
        for family in [&family, &user_family] {
            assert_eq!(family.name, "Apollo");
            assert_eq!(
                family
                    .themes
                    .iter()
                    .map(|theme| theme.name.as_str())
                    .collect::<Vec<_>>(),
                ["Apollo Dark", "Apollo Light"]
            );
        }

        for palette in APOLLO_PALETTES {
            let theme = load_apollo_theme(palette)?;
            assert_eq!(theme.name.as_ref(), palette.name);
            assert_eq!(theme.appearance(), palette.appearance);
        }
        Ok(())
    }

    #[test]
    fn apollo_style_uses_only_recognized_keys_and_valid_colors() -> Result<()> {
        let family: ThemeFamilyContent = serde_json::from_str(APOLLO_JSON)?;
        for theme in &family.themes {
            let raw_style = raw_apollo_theme_style(&theme.name)?;
            let raw_style = raw_style.as_object().context("style must be an object")?;
            let parsed_style = serde_json::to_value(&theme.style)?;
            for (key, value) in raw_style {
                if matches!(key.as_str(), "accents" | "players" | "syntax") {
                    continue;
                }
                let color_hex = value
                    .as_str()
                    .with_context(|| format!("{}: {key} must be a color", theme.name))?;
                color(color_hex)?;
                ensure!(
                    parsed_style.get(key).is_some_and(|value| !value.is_null()),
                    "{}: {key} is not a recognized theme key",
                    theme.name
                );
            }
            for (token, highlight) in &theme.style.syntax {
                let color_hex = highlight
                    .color
                    .as_deref()
                    .with_context(|| format!("{}: syntax {token} has no color", theme.name))?;
                color(color_hex)?;
            }
        }
        Ok(())
    }

    #[test]
    fn apollo_terminal_colors_match_official_palettes_exactly() -> Result<()> {
        for palette in APOLLO_PALETTES {
            let theme = load_apollo_theme(palette)?;
            let colors = theme.colors();
            assert_eq!(colors.terminal_background, color(palette.canvas)?);
            assert_eq!(colors.terminal_ansi_background, color(palette.canvas)?);
            assert_eq!(colors.terminal_foreground, color(palette.text_primary)?);
            assert_eq!(
                colors.terminal_bright_foreground,
                color(palette.text_bright)?
            );
            assert_eq!(theme.players().local().cursor, color(palette.accent)?);
            assert_eq!(
                theme.players().local().selection,
                color(palette.terminal_selection)?
            );

            let ansi = [
                colors.terminal_ansi_black,
                colors.terminal_ansi_red,
                colors.terminal_ansi_green,
                colors.terminal_ansi_yellow,
                colors.terminal_ansi_blue,
                colors.terminal_ansi_magenta,
                colors.terminal_ansi_cyan,
                colors.terminal_ansi_white,
            ];
            let bright = [
                colors.terminal_ansi_bright_black,
                colors.terminal_ansi_bright_red,
                colors.terminal_ansi_bright_green,
                colors.terminal_ansi_bright_yellow,
                colors.terminal_ansi_bright_blue,
                colors.terminal_ansi_bright_magenta,
                colors.terminal_ansi_bright_cyan,
                colors.terminal_ansi_bright_white,
            ];
            for (actual, expected) in ansi.iter().zip(palette.ansi) {
                assert_eq!(
                    *actual,
                    color(expected)?,
                    "{} ansi {expected}",
                    palette.name
                );
            }
            for (actual, expected) in bright.iter().zip(palette.bright) {
                assert_eq!(
                    *actual,
                    color(expected)?,
                    "{} bright {expected}",
                    palette.name
                );
            }
        }
        Ok(())
    }

    #[test]
    fn apollo_editor_ui_status_and_syntax_roles_match_palettes() -> Result<()> {
        for palette in APOLLO_PALETTES {
            let theme = load_apollo_theme(palette)?;
            let colors = theme.colors();
            let status = theme.status();
            let roles = [
                (
                    "editor.background",
                    colors.editor_background,
                    palette.canvas,
                ),
                (
                    "editor.gutter.background",
                    colors.editor_gutter_background,
                    palette.canvas,
                ),
                (
                    "tab_bar.background",
                    colors.tab_bar_background,
                    palette.canvas,
                ),
                (
                    "tab.inactive_background",
                    colors.tab_inactive_background,
                    palette.inactive_tab_fill,
                ),
                (
                    "tab.active_background",
                    colors.tab_active_background,
                    palette.active_tab_fill,
                ),
                (
                    "editor.foreground",
                    colors.editor_foreground,
                    palette.text_primary,
                ),
                ("text", colors.text, palette.text_primary),
                ("text.muted", colors.text_muted, palette.text_secondary),
                (
                    "text.placeholder",
                    colors.text_placeholder,
                    palette.text_inactive,
                ),
                ("text.accent", colors.text_accent, palette.accent),
                ("border.focused", colors.border_focused, palette.accent),
                (
                    "panel.focused_border",
                    colors.panel_focused_border,
                    palette.accent,
                ),
                ("error", status.error, palette.danger),
                ("warning", status.warning, palette.accent),
                ("success", status.success, palette.success),
                ("info", status.info, palette.info),
                ("created", status.created, palette.success),
                ("modified", status.modified, palette.accent),
                ("deleted", status.deleted, palette.danger),
                ("renamed", status.renamed, palette.info),
                ("conflict", status.conflict, palette.magenta),
                ("ignored", status.ignored, palette.text_inactive),
            ];
            for (role, actual, expected) in roles {
                assert_eq!(actual, color(expected)?, "{} {role}", palette.name);
            }

            let syntax = [
                ("comment", palette.text_inactive),
                ("keyword", palette.danger),
                ("string", palette.success),
                ("function", palette.success),
                ("type", palette.accent),
                ("number", palette.magenta),
                ("operator", palette.cyan),
                ("attribute", palette.info),
                ("variable", palette.text_primary),
            ];
            for (token, expected) in syntax {
                let actual = theme
                    .syntax()
                    .style_for_name(token)
                    .and_then(|style| style.color)
                    .with_context(|| format!("{}: missing syntax {token}", palette.name))?;
                assert_eq!(actual, color(expected)?, "{} syntax {token}", palette.name);
            }
        }
        Ok(())
    }

    #[test]
    fn apollo_text_and_controls_meet_contrast_minimums() -> Result<()> {
        for palette in APOLLO_PALETTES {
            let theme = load_apollo_theme(palette)?;
            let colors = theme.colors();
            let status = theme.status();
            let local_player = theme.players().local();

            assert_ne!(colors.ghost_element_hover, colors.title_bar_background);
            assert_ne!(colors.element_hover, colors.title_bar_background);
            assert!(
                contrast_ratio(
                    colors.border_focused.into(),
                    colors.title_bar_background.into()
                ) >= 3.0
            );
            let bases = [
                colors.editor_background,
                colors.background,
                colors.panel_background,
                colors.elevated_surface_background,
            ];
            let reading_surfaces = [
                colors.editor_background,
                colors.editor_gutter_background,
                colors.editor_active_line_background,
                colors.background,
                colors.surface_background,
                colors.elevated_surface_background,
                colors.panel_background,
                colors.status_bar_background,
                colors.title_bar_background,
                colors.toolbar_background,
                colors.terminal_background,
            ];
            // Selected tabs use dedicated ink instead of ordinary UI text.
            let active_tab = colors.tab_active_background;
            let tab_contrasts = [
                (
                    "active tab text",
                    color(palette.active_tab_ink)?,
                    active_tab,
                    MINIMUM_TEXT_CONTRAST,
                ),
                (
                    "inactive tab on tab bar",
                    colors.tab_inactive_background,
                    colors.tab_bar_background,
                    1.1,
                ),
                (
                    "active tab on tab bar",
                    active_tab,
                    colors.tab_bar_background,
                    MINIMUM_CONTROL_CONTRAST,
                ),
            ];
            for (role, foreground, background, minimum) in tab_contrasts {
                let ratio = contrast_ratio(composite(foreground, background), background.into());
                ensure!(
                    ratio >= minimum,
                    "{}: {role} contrast {ratio:.2}",
                    palette.name
                );
            }
            let inactive = colors.tab_inactive_background;
            for (role, ink) in [
                ("text", colors.text),
                ("icon", colors.icon),
                ("icon.muted", colors.icon_muted),
                ("error", status.error),
                ("info", status.info),
                ("created", status.created),
                ("modified", status.modified),
                ("conflict", status.conflict),
            ] {
                let ratio = contrast_ratio(composite(ink, inactive), inactive.into());
                ensure!(
                    ratio >= MINIMUM_TEXT_CONTRAST,
                    "{}: inactive tab {role} contrast {ratio:.2}",
                    palette.name
                );
            }
            let ui_surfaces = [
                colors.tab_bar_background,
                colors.tab_inactive_background,
                colors.editor_subheader_background,
                colors.element_background,
                colors.element_hover,
                colors.element_active,
                colors.element_selected,
                colors.ghost_element_hover,
                colors.ghost_element_active,
                colors.ghost_element_selected,
            ];
            // These overlays are only painted over the editor and terminal canvas.
            let canvas_overlays = [
                colors.search_match_background,
                colors.search_active_match_background,
                colors.editor_document_highlight_read_background,
                colors.editor_document_highlight_write_background,
                local_player.selection,
            ];
            let primary_text = [
                ("text", colors.text),
                ("text.muted", colors.text_muted),
                ("text.accent", colors.text_accent),
                ("editor.foreground", colors.editor_foreground),
                ("terminal.foreground", colors.terminal_foreground),
            ];
            let raw_style = raw_apollo_theme_style(palette.name)?;
            let syntax_names = raw_style["syntax"]
                .as_object()
                .context("syntax must be an object")?;
            let mut reading_text = vec![
                ("text.placeholder", colors.text_placeholder),
                ("editor.line_number", colors.editor_line_number),
                (
                    "editor.active_line_number",
                    colors.editor_active_line_number,
                ),
                ("error", status.error),
                ("warning", status.warning),
                ("success", status.success),
                ("info", status.info),
                ("hint", status.hint),
                ("created", status.created),
                ("deleted", status.deleted),
                ("modified", status.modified),
                ("renamed", status.renamed),
                ("conflict", status.conflict),
                ("ignored", status.ignored),
                ("hidden", status.hidden),
                ("unreachable", status.unreachable),
                ("predictive", status.predictive),
            ];
            for name in syntax_names.keys() {
                let syntax_color = theme
                    .syntax()
                    .style_for_name(name)
                    .and_then(|style| style.color)
                    .with_context(|| format!("{}: missing syntax {name}", palette.name))?;
                reading_text.push((String::as_str(name), syntax_color));
            }
            for accent in theme.accents().0.iter() {
                reading_text.push(("accent", *accent));
            }

            for base in bases {
                for surface in reading_surfaces.iter().chain(&ui_surfaces) {
                    let surface = composite(*surface, base);
                    for (role, text) in primary_text {
                        let ratio = contrast_ratio(composite(text, surface.into()), surface);
                        ensure!(
                            ratio >= MINIMUM_TEXT_CONTRAST,
                            "{}: {role} contrast {ratio:.2} on {surface:?}",
                            palette.name
                        );
                    }
                }
                for surface in reading_surfaces {
                    let surface = composite(surface, base);
                    for (role, text) in &reading_text {
                        let ratio = contrast_ratio(composite(*text, surface.into()), surface);
                        ensure!(
                            ratio >= MINIMUM_TEXT_CONTRAST,
                            "{}: {role} contrast {ratio:.2} on {surface:?}",
                            palette.name
                        );
                    }
                }

                let base_surface = composite(base, base);
                let controls = [
                    ("border.focused", colors.border_focused),
                    ("border.selected", colors.border_selected),
                    ("panel.focused_border", colors.panel_focused_border),
                    ("icon", colors.icon),
                    ("icon.muted", colors.icon_muted),
                    ("icon.accent", colors.icon_accent),
                    ("cursor", local_player.cursor),
                    (
                        "scrollbar.thumb.background",
                        colors.scrollbar_thumb_background,
                    ),
                    (
                        "scrollbar.thumb.hover_background",
                        colors.scrollbar_thumb_hover_background,
                    ),
                    (
                        "scrollbar.thumb.active_background",
                        colors.scrollbar_thumb_active_background,
                    ),
                ];
                for (role, control) in controls {
                    let ratio = contrast_ratio(composite(control, base), base_surface);
                    ensure!(
                        ratio >= MINIMUM_CONTROL_CONTRAST,
                        "{}: {role} contrast {ratio:.2} on {base_surface:?}",
                        palette.name
                    );
                }
            }

            for overlay in canvas_overlays {
                let surface = composite(overlay, colors.editor_background);
                for (role, text) in primary_text {
                    let ratio = contrast_ratio(composite(text, surface.into()), surface);
                    ensure!(
                        ratio >= MINIMUM_TEXT_CONTRAST,
                        "{}: {role} contrast {ratio:.2} on {surface:?}",
                        palette.name
                    );
                }
            }

            let cursor_text = colors.editor_background;
            let ratio = contrast_ratio(local_player.cursor.into(), cursor_text.into());
            ensure!(
                ratio >= MINIMUM_TEXT_CONTRAST,
                "{}: cursor text contrast {ratio:.2}",
                palette.name
            );
        }
        Ok(())
    }

    #[test]
    fn apollo_dark_uses_restricted_bright_black_only_for_terminal_ansi() -> Result<()> {
        fn collect_restricted_paths(value: &Value, path: String, paths: &mut Vec<String>) {
            match value {
                Value::String(color) if color.to_lowercase().starts_with("#665c54") => {
                    paths.push(path)
                }
                Value::Array(items) => {
                    for (index, item) in items.iter().enumerate() {
                        collect_restricted_paths(item, format!("{path}[{index}]"), paths);
                    }
                }
                Value::Object(fields) => {
                    for (key, field) in fields {
                        collect_restricted_paths(field, format!("{path}/{key}"), paths);
                    }
                }
                _ => {}
            }
        }

        let style = raw_apollo_theme_style(APOLLO_DARK.name)?;
        let mut restricted_paths = Vec::new();
        collect_restricted_paths(&style, String::new(), &mut restricted_paths);
        assert_eq!(restricted_paths, ["/terminal.ansi.bright_black"]);
        Ok(())
    }

    #[test]
    fn apollo_dark_chrome_uses_official_surface_color() -> Result<()> {
        let theme = load_apollo_theme(&APOLLO_DARK)?;
        let colors = theme.colors();
        let surface = color("#1d2021")?;
        assert_eq!(colors.surface_background, surface);
        assert_eq!(colors.background, surface);
        assert_eq!(colors.elevated_surface_background, surface);
        assert_eq!(colors.panel_background, surface);
        Ok(())
    }

    #[test]
    fn third_party_theme_with_apollo_name_replaces_bundled_theme() -> Result<()> {
        let registry = ThemeRegistry::new(Box::new(ApolloAssets));
        load_bundled_themes(&registry);
        load_user_theme(
            &registry,
            br##"{
                "name": "Third Party",
                "author": "Third Party",
                "themes": [{
                    "name": "Apollo Dark",
                    "appearance": "dark",
                    "style": { "editor.background": "#123456ff" }
                }]
            }"##,
        )?;

        assert_eq!(
            registry.get(APOLLO_DARK.name)?.colors().editor_background,
            color("#123456")?
        );
        assert_eq!(
            registry.get(APOLLO_LIGHT.name)?.colors().editor_background,
            color(APOLLO_LIGHT.canvas)?
        );
        Ok(())
    }

    fn init_apollo_settings(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings_store = SettingsStore::test(cx);
            cx.set_global(settings_store);
            crate::init(LoadThemes::All(Box::new(ApolloAssets)), cx);
        });
    }

    fn set_user_settings(cx: &mut TestAppContext, user_settings: &str) {
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.set_user_settings(user_settings, cx).result()
            })
        })
        .expect("user settings should parse");
        cx.run_until_parked();
    }

    fn active_theme(cx: &mut TestAppContext) -> Arc<Theme> {
        cx.update(|cx| GlobalTheme::theme(cx).clone())
    }

    #[gpui::test]
    fn apollo_selections_persist_through_user_settings_reload(cx: &mut TestAppContext) {
        init_apollo_settings(cx);

        for (mode, palette) in [("dark", &APOLLO_DARK), ("light", &APOLLO_LIGHT)] {
            let selection = format!(
                r#""theme": {{ "mode": "{mode}", "light": "Apollo Light", "dark": "Apollo Dark" }}"#
            );
            set_user_settings(cx, &format!("{{ {selection} }}"));
            assert_eq!(active_theme(cx).name.as_ref(), palette.name);

            set_user_settings(cx, &format!(r#"{{ {selection}, "buffer_font_size": 17 }}"#));
            assert_eq!(active_theme(cx).name.as_ref(), palette.name);
            assert_eq!(active_theme(cx).appearance(), palette.appearance);
        }
    }

    #[gpui::test]
    fn user_theme_overrides_win_over_apollo_colors(cx: &mut TestAppContext) {
        init_apollo_settings(cx);

        for palette in APOLLO_PALETTES {
            let name = palette.name;
            set_user_settings(
                cx,
                &format!(
                    r##"{{
                        "theme": "{name}",
                        "experimental.theme_overrides": {{ "text": "#abcdefff" }},
                        "theme_overrides": {{ "{name}": {{ "editor.background": "#123456ff" }} }}
                    }}"##
                ),
            );

            let theme = active_theme(cx);
            assert_eq!(theme.name.as_ref(), name);
            let colors = theme.colors();
            assert_eq!(
                Some(colors.editor_background),
                try_parse_color("#123456").ok()
            );
            assert_eq!(Some(colors.text), try_parse_color("#abcdef").ok());
            assert_eq!(
                Some(colors.terminal_ansi_red),
                try_parse_color(palette.ansi[1]).ok()
            );
        }
    }
}

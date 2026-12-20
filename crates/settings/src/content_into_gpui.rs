use gpui::{
    FontFeatureTag, FontFeatures, FontStyle, FontWeight, Modifiers, Pixels, SharedString,
    WindowBackgroundAppearance, px,
};
use settings_content::{
    FontFamilyName, FontFeaturesContent, FontSize, FontStyleContent, FontWeightContent,
    ModifiersContent, PixelSetting, WindowBackgroundContent,
};
use util::ResultExt as _;

/// A trait for converting settings content types into their GPUI equivalents.
pub trait IntoGpui {
    type Output;
    fn into_gpui(self) -> Self::Output;
}

impl IntoGpui for FontStyleContent {
    type Output = FontStyle;

    fn into_gpui(self) -> Self::Output {
        match self {
            FontStyleContent::Normal => FontStyle::Normal,
            FontStyleContent::Italic => FontStyle::Italic,
            FontStyleContent::Oblique => FontStyle::Oblique,
        }
    }
}

impl IntoGpui for FontWeightContent {
    type Output = FontWeight;

    fn into_gpui(self) -> Self::Output {
        FontWeight(self.0.clamp(100., 950.))
    }
}

impl IntoGpui for FontFeaturesContent {
    type Output = FontFeatures;

    fn into_gpui(self) -> Self::Output {
        FontFeatures::new(
            self.0
                .into_iter()
                .filter_map(|(tag, value)| Some((tag.parse::<FontFeatureTag>().log_err()?, value))),
        )
    }
}

impl IntoGpui for WindowBackgroundContent {
    type Output = WindowBackgroundAppearance;

    fn into_gpui(self) -> Self::Output {
        match self {
            WindowBackgroundContent::Opaque => WindowBackgroundAppearance::Opaque,
            WindowBackgroundContent::Transparent => WindowBackgroundAppearance::Transparent,
            WindowBackgroundContent::Blurred => WindowBackgroundAppearance::Blurred,
            WindowBackgroundContent::MicaBackdrop => WindowBackgroundAppearance::MicaBackdrop,
            WindowBackgroundContent::MicaAltBackdrop => WindowBackgroundAppearance::MicaAltBackdrop,
        }
    }
}

impl IntoGpui for ModifiersContent {
    type Output = Modifiers;

    fn into_gpui(self) -> Self::Output {
        Modifiers {
            control: self.control,
            alt: self.alt,
            shift: self.shift,
            platform: self.platform,
            function: self.function,
        }
    }
}

impl IntoGpui for FontSize {
    type Output = Pixels;

    fn into_gpui(self) -> Self::Output {
        px(self.0)
    }
}

impl IntoGpui for PixelSetting {
    type Output = Pixels;

    fn into_gpui(self) -> Self::Output {
        px(self.0)
    }
}

struct FontDefaults {
    mono: SharedString,
    sans: SharedString,
}

impl FontDefaults {
    fn select(
        available: impl Fn(&'static str) -> bool,
        system_mono: impl FnOnce() -> Option<SharedString>,
    ) -> anyhow::Result<Self> {
        const MONO: &str = "Rec Mono St.Helens";
        const SANS: &str = "Rec Sans Mt.Baker";
        let mono = if available(MONO) {
            MONO.into()
        } else {
            system_mono().ok_or_else(|| anyhow::anyhow!("Install a monospace font to run Worms"))?
        };
        let sans = if available(SANS) {
            SANS
        } else {
            ".SystemUIFont"
        };
        Ok(Self {
            mono,
            sans: sans.into(),
        })
    }

    fn resolve(&self, name: FontFamilyName) -> SharedString {
        match &*name.0 {
            ".ZedSans" | "Zed Plex Sans" => self.sans.clone(),
            ".ZedMono" | "Zed Plex Mono" => self.mono.clone(),
            _ => SharedString::from(name.0),
        }
    }
}

static DESKTOP_FONTS: std::sync::OnceLock<FontDefaults> = std::sync::OnceLock::new();

/// Initialize before loading settings. Platform lookups, unlike TextSystem::resolve_font,
/// report missing families instead of silently substituting a proportional font.
pub fn init_font_defaults(platform: &dyn gpui::PlatformTextSystem) -> anyhow::Result<()> {
    let defaults = FontDefaults::select(
        |family| platform.font_id(&gpui::font(family)).is_ok(),
        || {
            platform
                .generic_font_family(gpui::GenericFontFamily::Monospace)
                .filter(|family| platform.font_id(&gpui::font(family.clone())).is_ok())
        },
    )?;
    DESKTOP_FONTS
        .set(defaults)
        .map_err(|_| anyhow::anyhow!("Font defaults already initialized"))
}

// Headless settings consumers do not have a platform text system.
static HEADLESS_FONTS: FontDefaults = FontDefaults {
    mono: SharedString::new_static(if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(target_os = "windows") {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }),
    sans: SharedString::new_static(".SystemUIFont"),
};

impl IntoGpui for FontFamilyName {
    type Output = SharedString;

    fn into_gpui(self) -> Self::Output {
        DESKTOP_FONTS.get().unwrap_or(&HEADLESS_FONTS).resolve(self)
    }
}

#[cfg(test)]
mod tests {
    use gpui::FontWeight;
    use settings_content::FontWeightContent;

    #[test]
    fn installed_rec_families_are_selected_independently() {
        use super::FontDefaults;
        use settings_content::FontFamilyName;

        let mono = "Rec Mono St.Helens";
        let sans = "Rec Sans Mt.Baker";
        for installed in [vec![mono, sans], vec![mono], vec![sans], vec!["Helvetica"]] {
            let defaults = FontDefaults::select(
                |family| installed.contains(&family),
                || Some("Liberation Mono".into()),
            )
            .expect("a platform monospace font is available");
            let resolve = |name: &str| defaults.resolve(FontFamilyName::from(name.to_owned()));
            for alias in [".ZedMono", "Zed Plex Mono"] {
                let expected = if installed.contains(&mono) {
                    mono
                } else {
                    "Liberation Mono"
                };
                assert_eq!(resolve(alias).as_str(), expected);
            }
            for alias in [".ZedSans", "Zed Plex Sans"] {
                let expected = if installed.contains(&sans) {
                    sans
                } else {
                    ".SystemUIFont"
                };
                assert_eq!(resolve(alias).as_str(), expected);
            }
            assert_eq!(resolve("My Font").as_str(), "My Font");
        }
        assert!(FontDefaults::select(|family| family == "Helvetica", || None).is_err());
    }

    #[test]
    fn installed_rec_mono_skips_system_font_lookup() -> anyhow::Result<()> {
        let mut queried = false;
        let defaults = super::FontDefaults::select(
            |family| family == "Rec Mono St.Helens",
            || {
                queried = true;
                Some("Menlo".into())
            },
        )?;
        assert_eq!(defaults.mono.as_str(), "Rec Mono St.Helens");
        assert!(!queried);
        Ok(())
    }

    #[test]
    fn test_font_weight_content_constants_match_gpui() {
        assert_eq!(FontWeightContent::THIN.0, FontWeight::THIN.0);
        assert_eq!(FontWeightContent::EXTRA_LIGHT.0, FontWeight::EXTRA_LIGHT.0);
        assert_eq!(FontWeightContent::LIGHT.0, FontWeight::LIGHT.0);
        assert_eq!(FontWeightContent::NORMAL.0, FontWeight::NORMAL.0);
        assert_eq!(FontWeightContent::MEDIUM.0, FontWeight::MEDIUM.0);
        assert_eq!(FontWeightContent::SEMIBOLD.0, FontWeight::SEMIBOLD.0);
        assert_eq!(FontWeightContent::BOLD.0, FontWeight::BOLD.0);
        assert_eq!(FontWeightContent::EXTRA_BOLD.0, FontWeight::EXTRA_BOLD.0);
        assert_eq!(FontWeightContent::BLACK.0, FontWeight::BLACK.0);
    }
}

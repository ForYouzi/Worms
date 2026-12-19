// This crate was essentially pulled out verbatim from main `zed` crate to avoid having to run RustEmbed macro whenever zed has to be rebuilt. It saves a second or two on an incremental build.

use anyhow::Context as _;
use gpui::{App, AssetSource, Result, SharedString};

// Release builds embed the assets; dev builds read them from the checkout at
// runtime so edits show up on the next launch without a rebuild and no
// build-time path is baked in (which corgi's sandbox rejects). See
// `util::fs_embed!`.
util::fs_embed! {
    pub struct Assets,
    crate_relative = "../../assets",
    root_relative = "assets",
    include = [
        "fonts/**/*",
        "icons/**/*",
        "images/**/*",
        "themes/**/*",
        "*.md",
    ],
    exclude = [
        "themes/src/*",
        "*.DS_Store",
        "icons/acp_registry.svg",
        "icons/ai_*.svg",
        "icons/copilot*.svg",
        "icons/inception.svg",
        "icons/thinking_mode*.svg",
        "icons/thread_from_summary.svg",
        "icons/tool_delete_file.svg",
        "icons/tool_diagnostics.svg",
        "icons/tool_hammer.svg",
        "icons/tool_pencil.svg",
        "icons/tool_search.svg",
        "icons/tool_terminal.svg",
        "icons/tool_think.svg",
        "icons/zed_agent*.svg",
        "icons/zed_assistant.svg",
        "icons/zed_predict*.svg",
        "icons/zed_src_*.svg",
        "images/delta_*.svg",
        "images/zed_x_copilot.svg",
    ],
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        Self::get(path)
            .map(|f| Some(f.data))
            .with_context(|| format!("loading asset at path {path:?}"))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter_map(|p| {
                if p.starts_with(path) {
                    Some(p.into())
                } else {
                    None
                }
            })
            .collect())
    }
}

impl Assets {
    /// Populate the [`TextSystem`] of the given [`AppContext`] with all `.ttf` fonts in the `fonts` directory.
    pub fn load_fonts(&self, cx: &App) -> anyhow::Result<()> {
        let font_paths = self.list("fonts")?;
        let mut embedded_fonts = Vec::new();
        for font_path in font_paths {
            if font_path.ends_with(".ttf") {
                let font_bytes = cx
                    .asset_source()
                    .load(&font_path)?
                    .expect("Assets should never return None");
                embedded_fonts.push(font_bytes);
            }
        }

        cx.text_system().add_fonts(embedded_fonts)
    }

    pub fn load_test_fonts(&self, cx: &App) {
        cx.text_system()
            .add_fonts(vec![
                self.load("fonts/rec-mountain/RecMonoSt.Helens-Regular.ttf")
                    .unwrap()
                    .unwrap(),
            ])
            .unwrap()
    }
}

#[test]
fn desktop_assets_keep_file_icons_but_exclude_ai_media() {
    for path in [
        "icons/file_icons/ai.svg",
        "icons/file_icons/rust.svg",
        "icons/sparkle.svg",
        "icons/tool_web.svg",
    ] {
        assert!(Assets::get(path).is_some(), "missing {path}");
    }
    for path in [
        "icons/acp_registry.svg",
        "icons/ai_anthropic.svg",
        "icons/copilot_disabled.svg",
        "icons/inception.svg",
        "icons/thinking_mode.svg",
        "icons/thread_from_summary.svg",
        "icons/tool_delete_file.svg",
        "icons/tool_diagnostics.svg",
        "icons/tool_hammer.svg",
        "icons/tool_pencil.svg",
        "icons/tool_search.svg",
        "icons/tool_terminal.svg",
        "icons/tool_think.svg",
        "icons/zed_src_extension.svg",
        "icons/zed_agent.svg",
        "icons/zed_assistant.svg",
        "icons/zed_predict.svg",
        "images/delta_announcement_diagram.svg",
        "images/zed_x_copilot.svg",
        "sounds/agent_done.wav",
        "sounds/mute.wav",
        "sounds/joined_call.wav",
        "sounds/start_screenshare.wav",
    ] {
        assert!(Assets::get(path).is_none(), "unexpected {path}");
    }
}

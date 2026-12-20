# Worms

![Worms, a desktop text editor with a folded gold W and file tabs colored by Git status](./assets/readme/worms-hero.svg)

Worms is a keyboard-first desktop text editor inspired by and forked from [Zed](https://github.com/zed-industries/zed). Open a folder and start editing in Vim mode. No editor account, sign-in prompt, or built-in AI. Keep the language servers, debugger, terminal, Git tools, and extensions you use every day.

[Downloads](https://github.com/ForYouzi/Worms/releases) · [Wiki](https://github.com/ForYouzi/Worms/wiki) · [简体中文](./wiki/Home-zh-CN.md) · [Build from source](./wiki/Development.md)

## Keep your files in sight

![Worms in Apollo Dark with a project tree and wrapped file tabs](./assets/readme/apollo-dark.png)

Tabs wrap into rows in each pane by default. The back and forward buttons are hidden, but keyboard history still works. For a single scrolling row, turn off **Wrap Tabs** in Settings or use:

```json
{
  "tab_bar": { "wrap": false }
}
```

## Open a project from your shell

Choose the [release archive](https://github.com/ForYouzi/Worms/releases) for your platform and [verify the checksum](./wiki/Releases.md). On macOS, move Worms to Applications and run **Install ww** from the command palette. On Linux and Windows, add the extracted `Worms/bin` directory to your `PATH`.

```sh
ww .
ww README.md
ww 'src/main.rs:42:1'
```

## Make it yours

![Worms in Apollo Light with syntax highlighting and the active file selected](./assets/readme/apollo-light.png)

- **Vim:** Press `i` to type and `Esc` to return to Normal mode. Set `"vim_mode": false` in settings to turn Vim off.
- **Key bindings:** In Vim mode, `;` opens command mode just like `:`. Use **Open Keymap File** to edit `keymap.json`, for example to [make `;` repeat a find again](./wiki/Editing.md).
- **Fonts:** Worms ships without fonts. For code it uses Rec Mono St.Helens if installed, otherwise the system monospace font. For the interface it uses Rec Sans Mt.Baker if installed, otherwise the system UI font.
- **Themes:** Choose Apollo Dark or Apollo Light, or install a theme from [Extensions](./wiki/Extensions.md).

## Credits and license

Worms is an independent fork, not an official Zed release. Thanks to Zed Industries and the Zed contributors for the editor and [GPUI](https://github.com/zed-industries/gpui). The bundled [Apollo palette](https://github.com/apollo-theme/apollo-palette) builds on Gruvbox. See [theme credits](./assets/themes/LICENSES).

The source is primarily [GPL-3.0-or-later](./LICENSE-GPL), with [Apache-2.0](./LICENSE-APACHE) components where marked. See [Contributing](./CONTRIBUTING.md) for development and review guidelines.

# Editing and navigation

[简体中文](https://github.com/ForYouzi/Worms/wiki/Editing-zh-CN)

## Find a file or command

Open a folder, then press `Cmd+P` on macOS or `Ctrl+P` on Linux and Windows to find a file by name. Add Shift to open the command palette. These are the default shortcuts; a custom keymap can change them.

Search for `worms: open settings` or `worms: open default settings` in the palette. Keymaps still use action names such as `zed::OpenSettings`. The built-in icon theme is **Worms (Default)**. Existing settings that use `Zed (Default)` still work.

Use project search to find text across files. Split the editor to compare files side by side. Pin a tab to keep it apart from unpinned files. The back and forward buttons follow navigation history, not the order of tabs.

A solid highlight with slanted ends marks the selected tab. In Apollo Dark it is gold. A dot marks unsaved changes.

Tab names show each file's Git status in color, so new, modified and conflicted files look different. A mark on the file icon shows errors and warnings. The selected tab keeps one color so its name stays readable on the highlight.

These tab settings are on by default:

| Setting | Shows | Other values |
| --- | --- | --- |
| `"tabs": { "file_icons": true }` | File icons | `false` hides them |
| `"tabs": { "git_status": true }` | Git status colors | `false` hides them |
| `"tabs": { "show_diagnostics": "all" }` | Errors and warnings | `"errors"` shows errors only; `"off"` hides both |

## Wrap file tabs

Enable **Wrap Tabs** in Settings, or add `"tab_bar": { "wrap": true }` to your settings file. Tabs wrap within each pane. The history arrows disappear, but keyboard navigation still works. Set `"wrap": false` to return to a single scrolling row.

When the rows fill up, scroll through the tabs or use **Show All Tabs** to search across panes.

## Editor preferences

Worms follows the system appearance with Apollo Dark and Apollo Light. Use the theme selector to choose another theme.

The UI defaults to Rec Sans Mt.Baker at size 13. The editor defaults to Rec Mono St.Helens at size 14. The terminal inherits the editor’s font and size. Your explicit settings take precedence. If a glyph is missing, Worms uses the platform’s fallback fonts.

Worms shows a merge conflict indicator by default. Set `"git": { "show_merge_conflict_indicator": false }` to hide it. You can still review and resolve conflicts in the Git panel.

Usage metrics and crash reports are off by default. Worms does not poll Zed for app updates. Check [Desktop releases](https://github.com/ForYouzi/Worms/wiki/Releases) for new versions.

## Customize Vim

Vim mode is on by default. Set `"vim_mode": false` to turn it off. Open **Open Keymap File** from the command palette to edit `keymap.json`. Add this object inside the existing array to make `;` act like `:` in Normal mode:

```json
{
  "context": "Editor && vim_mode == normal && !menu",
  "bindings": {
    ";": ["workspace::SendKeystrokes", ":"]
  }
}
```

Save the file, focus the editor and press Escape, then `;`. Insert mode still types a semicolon. Remove the binding to restore repeat-find. Add more bindings to the same object for other Normal-mode shortcuts.

## Share support details

Run `worms: about` or choose **About Worms**. The window shows the version, commit SHA, release channel, OS name and version, CPU architecture, and paths to the config folder, log file, data folder and extensions folder. **Copy Details** copies the same text to the clipboard, not the contents of those files. Check paths for private information before sharing.

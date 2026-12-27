# Editing and navigation

[简体中文](https://github.com/ForYouzi/Worms/wiki/Editing-zh-CN)

## Find a file or command

Open a folder, then press `Cmd+P` on macOS or `Ctrl+P` on Linux and Windows to find a file by name. Add Shift to open the command palette. These are the default shortcuts; a custom keymap can change them.

Search for `worms: open settings` or `worms: open default settings` in the palette. Keymaps still use action names such as `zed::OpenSettings`. The built-in icon theme is **Worms (Default)**. Existing settings that use `Zed (Default)` still work.

Use project search to find text across files. Split the editor to compare files side by side. Pin a tab to keep it apart from unpinned files. The back and forward buttons follow navigation history, not the order of tabs.

Every tab has slanted ends. Hovering highlights the same shape, including the close button. The selected tab has the strongest highlight, gold in Apollo Dark. A dot marks unsaved changes.

Tab names show each file's Git status in color, so new, modified and conflicted files look different. A mark on the file icon shows errors and warnings. The selected tab keeps one color so its name stays readable on the highlight.

These tab settings are on by default:

| Setting | Shows | Other values |
| --- | --- | --- |
| `"tabs": { "file_icons": true }` | File icons | `false` hides them |
| `"tabs": { "git_status": true }` | Git status colors | `false` hides them |
| `"tabs": { "show_diagnostics": "all" }` | Errors and warnings | `"errors"` shows errors only; `"off"` hides both |

## Wrap file tabs

Tabs wrap within each pane by default. Wrapping hides the history arrows, but keyboard navigation still works. For a single scrolling row, turn off **Wrap Tabs** in Settings or add `"tab_bar": { "wrap": false }` to your settings file.

When the rows fill up, scroll through the tabs or use **Show All Tabs** to search across panes.

## Editor preferences

Worms follows the system appearance with Apollo Dark and Apollo Light. Use the theme selector to choose another theme.

Worms ships without fonts. The editor uses Rec Mono St.Helens at size 14 if installed. Otherwise it uses the system monospace font, such as Menlo on macOS or Consolas on Windows. The interface uses Rec Sans Mt.Baker at size 13 if installed, or the system UI font. The terminal inherits the editor’s font and size. Your explicit settings take precedence. If a glyph is missing, Worms uses the platform’s fallback fonts.

Worms shows a merge conflict indicator by default. Set `"git": { "show_merge_conflict_indicator": false }` to hide it. You can still review and resolve conflicts in the Git panel.

Usage metrics and crash reports are off by default. Worms does not poll Zed for app updates. Check [Desktop releases](https://github.com/ForYouzi/Worms/wiki/Releases) for new versions.

## Text sizes

Interface text uses `ui_font_size`. Editor text uses `buffer_font_size`. Interface text is never larger than these sizes, so titles are bolder instead. Headings in the Markdown preview are never larger than its own font size.

Some text can be smaller. Open **Settings → Appearance → Text Sizes** to set each kind as a percentage, from 50 to 100:

| Key in `text_sizes` | Text | Default | Percentage of |
| --- | --- | --- | --- |
| `small` | Descriptions, dates and status | 92 | `ui_font_size` |
| `extra_small` | Badges and counts | 77 | `ui_font_size` |
| `shortcuts` | Keyboard shortcuts beside commands and buttons | 92 | `ui_font_size` |
| `tab_paths` | Paths beside tab titles | 100 | `ui_font_size` |
| `file_headers` | File names, paths and breadcrumbs in diffs and other multi-file editors | 100 | `buffer_font_size` |
| `inline_diagnostics` | Diagnostics at the end of a line | 100 | `buffer_font_size` |
| `code_lens` | Code lenses above a line | 90 | `buffer_font_size` |

Inside an editor, small text and shortcuts are percentages of `buffer_font_size`, so they match the text around them.

For example, this makes small text and shortcuts full size:

```json
{ "text_sizes": { "small": 100, "shortcuts": 100 } }
```

The commit message editor uses `buffer_font_size` unless you set `git_commit_buffer_font_size`. The Markdown preview uses `ui_font_size` unless you set `markdown_preview.font_size`.

## Customize Vim

Vim mode is on by default. Set `"vim_mode": false` to turn it off. In Normal and Visual mode, and in panels such as the project panel, `;` opens command mode just like `:`. After a count, as in `3;`, it starts with a line range; in Visual mode it starts with the selection. After an operator, as in `d;`, `;` still repeats the last find, and `,` repeats it backward.

To make `;` repeat the last find in Normal and Visual mode instead, open **Open Keymap File** from the command palette. A new `keymap.json` already has this object with the line commented out; uncomment it. In an older `keymap.json`, add the whole object to the array:

```json
{
  "context": "Editor && (vim_mode == normal || vim_mode == visual) && !menu",
  "bindings": {
    ";": "vim::RepeatFind"
  }
}
```

Save the file and press Escape. `:` still opens command mode, and Insert mode still types a semicolon. Add more bindings to the same object for other Vim shortcuts.

## Use Helix keys

Set `"helix_mode": true` to use Helix keys. In Normal mode and in panels, press `Space W`, then an arrow key to focus the pane in that direction, `Shift+H/J/K/L` to swap with a neighbor, or `W` to focus the next pane. In Helix mode, `Ctrl+W` followed by `Shift+H/J/K/L` also swaps panes. In Vim mode, those keys still move the pane.

## Share support details

Run `worms: about` or choose **About Worms**. The window shows the version, a short commit SHA, OS name and version, CPU architecture, and paths to the config folder, log file, data folder and extensions folder. Preview builds also show their release channel. Hover over the commit or a path to see it in full, or use the folder button to show a path in the file manager. The links open the documentation, release notes, issue tracker and licenses.

**Copy Details** copies the full version, commit, channel, system and paths to the clipboard, not the contents of those files. Check paths for private information before sharing.

# Editing and navigation

[[简体中文|Editing-zh-CN]]

## Find a file or command

Open a folder, then press `Cmd+P` on macOS or `Ctrl+P` on Linux and Windows to find a file by name. Add Shift to open the command palette. These are the default shortcuts; a custom keymap can change them.

Use project search to find text across files. Split the editor to compare files side by side. Pin a tab to keep it apart from unpinned files. The back and forward buttons follow navigation history, not the order of tabs.

## Wrap file tabs

Enable **Wrap Tabs** in Settings, or add `"tab_bar": { "wrap": true }` to your settings file. Tabs wrap within each pane. The history arrows disappear, but keyboard navigation still works. Set `"wrap": false` to return to a single scrolling row.

When the rows fill up, scroll through the tabs or use **Show All Tabs** to search across panes.

## Editor preferences

Worms follows the system appearance with Apollo Dark and Apollo Light. Use the theme selector to choose another theme. The default UI font size is 13 and the editor font size is 14. Your explicit settings take precedence.

Worms shows a merge conflict indicator by default. Set `"git": { "show_merge_conflict_indicator": false }` to hide it. You can still review and resolve conflicts in the Git panel.

Usage metrics and crash reports are off by default. Worms does not poll Zed for app updates. Check [[Desktop releases|Releases]] for new versions.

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

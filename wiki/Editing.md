# Editing and navigation

[[简体中文|Editing-zh-CN]]

## Find a file or command

Open a folder, then press `Cmd+P` on macOS or `Ctrl+P` on Linux and Windows to find a file by name. Add Shift to open the command palette. These are the default shortcuts; a custom keymap can change them.

Use project search to find text across files. Split the editor to compare files side by side. Pin a tab to keep it apart from unpinned files. The back and forward buttons follow navigation history, not the order of tabs.

## Customize Vim

In the settings file, `"vim_mode": true` enables Vim and `"vim_mode": false` turns it off. Open **Open Keymap File** from the command palette to edit `keymap.json`. Add this object inside the existing array to make `;` act like `:` in Normal mode:

```json
{
  "context": "Editor && vim_mode == normal && !menu",
  "bindings": {
    ";": ["workspace::SendKeystrokes", ":"]
  }
}
```

Save the file, focus the editor and press Escape, then `;`. Insert mode still types a semicolon. Remove the binding to restore repeat-find. Add more bindings to the same object for other Normal-mode shortcuts.

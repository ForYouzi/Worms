# 编辑与导航

[[English|Editing]]

## 查找文件或命令

打开文件夹后，在 macOS 上按 `Cmd+P`，在 Linux 和 Windows 上按 `Ctrl+P`，即可按名称查找文件。同时按住 Shift 可打开命令面板。这些是默认快捷键，自定义键位后可能不同。

使用项目搜索跨文件查找文本。拆分编辑器窗格可以并排比较文件。固定标签页可以将其与未固定的文件分开。后退和前进按钮按浏览历史导航，而不是按标签页顺序切换。

## 自定义 Vim

在设置文件中，`"vim_mode": true` 启用 Vim，`"vim_mode": false` 关闭 Vim。从命令面板运行 **Open Keymap File**，编辑 `keymap.json`。将以下对象添加到已有数组中，使普通模式下的 `;` 等同于 `:`：

```json
{
  "context": "Editor && vim_mode == normal && !menu",
  "bindings": {
    ";": ["workspace::SendKeystrokes", ":"]
  }
}
```

保存文件，聚焦编辑器，按 Escape，再按 `;`。插入模式下仍可输入分号。删除该绑定即可恢复重复查找功能。在同一对象中添加其他绑定，即可自定义更多普通模式快捷键。

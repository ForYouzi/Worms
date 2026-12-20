# 编辑与导航

[English](https://github.com/ForYouzi/Worms/wiki/Editing)

## 查找文件或命令

打开文件夹后，在 macOS 上按 `Cmd+P`，在 Linux 和 Windows 上按 `Ctrl+P`，即可按名称查找文件。同时按住 Shift 可打开命令面板。这些是默认快捷键，自定义键位后可能不同。

使用项目搜索跨文件查找文本。拆分编辑器窗格可以并排比较文件。固定标签页可以将其与未固定的文件分开。后退和前进按钮按浏览历史导航，而不是按标签页顺序切换。

两端倾斜的纯色背景表示当前选中的标签页。在 Apollo Dark 中，背景为金色。圆点表示文件有未保存的更改。

标签页名称用颜色显示文件的 Git 状态，新建、已修改和有冲突的文件颜色各不相同。文件图标上的标记表示错误和警告。选中的标签页只用一种颜色，以便在高亮背景上看清文件名。

以下标签页设置默认开启：

| 设置 | 显示内容 | 其他取值 |
| --- | --- | --- |
| `"tabs": { "file_icons": true }` | 文件图标 | `false` 隐藏图标 |
| `"tabs": { "git_status": true }` | Git 状态颜色 | `false` 隐藏颜色 |
| `"tabs": { "show_diagnostics": "all" }` | 错误和警告 | `"errors"` 只显示错误；`"off"` 全部隐藏 |

## 标签页换行

在设置中启用 **Wrap Tabs**，或在设置文件中添加 `"tab_bar": { "wrap": true }`。标签页会在各自的窗格内换行。历史导航箭头将隐藏，但仍可使用键盘导航。将 `"wrap": false` 设为默认值即可恢复单行滚动。

各行填满后，可以滚动浏览标签页，或使用 **Show All Tabs** 跨窗格搜索。

## 编辑器偏好设置

Worms 根据系统外观切换 Apollo Dark 和 Apollo Light。可用主题选择器切换到其他主题。

Worms 不附带字体。编辑器优先使用已安装的 Rec Mono St.Helens，否则使用系统等宽字体，如 macOS 上的 Menlo 或 Windows 上的 Consolas。编辑器字号为 14。界面优先使用已安装的 Rec Sans Mt.Baker，否则使用系统界面字体。界面字号为 13。终端沿用编辑器的字体和字号。手动指定的设置优先。缺少字形时，Worms 会使用系统的回退字体。

默认显示合并冲突提示。设置 `"git": { "show_merge_conflict_indicator": false }` 即可隐藏提示。仍可在 Git 面板中查看并解决冲突。

默认关闭使用情况统计和崩溃报告。Worms 不会向 Zed 轮询应用更新。请在[桌面版发布](https://github.com/ForYouzi/Worms/wiki/Releases-zh-CN)中查看新版本。

## 自定义 Vim

默认启用 Vim 模式。设置 `"vim_mode": false` 即可关闭。从命令面板运行 **Open Keymap File**，编辑 `keymap.json`。将以下对象添加到已有数组中，使普通模式下的 `;` 等同于 `:`：

```json
{
  "context": "Editor && vim_mode == normal && !menu",
  "bindings": {
    ";": ["workspace::SendKeystrokes", ":"]
  }
}
```

保存文件，聚焦编辑器，按 Escape，再按 `;`。插入模式下仍可输入分号。删除该绑定即可恢复重复查找功能。在同一对象中添加其他绑定，即可自定义更多普通模式快捷键。

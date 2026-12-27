# 编辑与导航

[English](https://github.com/ForYouzi/Worms/wiki/Editing)

## 查找文件或命令

打开文件夹后，在 macOS 上按 `Cmd+P`，在 Linux 和 Windows 上按 `Ctrl+P`，即可按名称查找文件。同时按住 Shift 可打开命令面板。这些是默认快捷键，自定义键位后可能不同。

在命令面板中搜索 `worms: open settings` 或 `worms: open default settings`。键位映射仍使用 `zed::OpenSettings` 等操作名。内置图标主题名为 **Worms (Default)**。已有设置中的 `Zed (Default)` 仍然有效。

使用项目搜索跨文件查找文本。拆分编辑器窗格可以并排比较文件。固定标签页可以将其与未固定的文件分开。后退和前进按钮按浏览历史导航，而不是按标签页顺序切换。

每个标签页的两端都呈斜边。鼠标悬停时，整个标签页会沿斜边高亮，包括关闭按钮。选中的标签页最醒目，在 Apollo Dark 中为金色。圆点表示文件有未保存的更改。

标签页名称用颜色显示文件的 Git 状态，新建、已修改和有冲突的文件颜色各不相同。文件图标上的标记表示错误和警告。选中的标签页只用一种颜色，以便在高亮背景上看清文件名。

以下标签页设置默认开启：

| 设置 | 显示内容 | 其他取值 |
| --- | --- | --- |
| `"tabs": { "file_icons": true }` | 文件图标 | `false` 隐藏图标 |
| `"tabs": { "git_status": true }` | Git 状态颜色 | `false` 隐藏颜色 |
| `"tabs": { "show_diagnostics": "all" }` | 错误和警告 | `"errors"` 只显示错误；`"off"` 全部隐藏 |

## 标签页换行

标签页默认在各自的窗格内换行。换行时会隐藏历史导航箭头，但仍可使用键盘导航。如需单行滚动，请在设置中关闭 **Wrap Tabs**，或在设置文件中添加 `"tab_bar": { "wrap": false }`。

各行填满后，可以滚动浏览标签页，或使用 **Show All Tabs** 跨窗格搜索。

## 编辑器偏好设置

Worms 根据系统外观切换 Apollo Dark 和 Apollo Light。可用主题选择器切换到其他主题。

Worms 不附带字体。编辑器优先使用已安装的 Rec Mono St.Helens，否则使用系统等宽字体，如 macOS 上的 Menlo 或 Windows 上的 Consolas。编辑器字号为 14。界面优先使用已安装的 Rec Sans Mt.Baker，否则使用系统界面字体。界面字号为 13。终端沿用编辑器的字体和字号。手动指定的设置优先。缺少字形时，Worms 会使用系统的回退字体。

默认显示合并冲突提示。设置 `"git": { "show_merge_conflict_indicator": false }` 即可隐藏提示。仍可在 Git 面板中查看并解决冲突。

默认关闭使用情况统计和崩溃报告。Worms 不会向 Zed 轮询应用更新。请在[桌面版发布](https://github.com/ForYouzi/Worms/wiki/Releases-zh-CN)中查看新版本。

## 文字大小

界面文字使用 `ui_font_size`，编辑器文字使用 `buffer_font_size`。界面文字不会大于这两个字号，标题改用更粗的字重来区分。Markdown 预览中的标题也不会大于预览自身的字号。

部分文字可以更小。打开 **Settings → Appearance → Text Sizes**，可按百分比分别设置，范围为 50 到 100：

| `text_sizes` 中的键 | 文字 | 默认值 | 相对于 |
| --- | --- | --- | --- |
| `small` | 说明、日期和状态 | 92 | `ui_font_size` |
| `extra_small` | 徽标和计数 | 77 | `ui_font_size` |
| `shortcuts` | 命令和按钮旁的快捷键 | 92 | `ui_font_size` |
| `tab_paths` | 标签页标题旁的路径 | 100 | `ui_font_size` |
| `file_headers` | 差异视图等多文件编辑器中的文件名、路径和面包屑 | 100 | `buffer_font_size` |
| `inline_diagnostics` | 行尾的诊断信息 | 100 | `buffer_font_size` |
| `code_lens` | 代码行上方的 Code Lens | 90 | `buffer_font_size` |

在编辑器内部，小号文字和快捷键按 `buffer_font_size` 的百分比计算，以便与周围文字保持一致。

例如，下面的设置让小号文字和快捷键使用完整字号：

```json
{ "text_sizes": { "small": 100, "shortcuts": 100 } }
```

提交信息编辑器使用 `buffer_font_size`，除非设置了 `git_commit_buffer_font_size`。Markdown 预览使用 `ui_font_size`，除非设置了 `markdown_preview.font_size`。

## 自定义 Vim

默认启用 Vim 模式。设置 `"vim_mode": false` 即可关闭。在普通模式、可视模式以及项目面板等面板中，`;` 与 `:` 一样会进入命令模式。带计数时，例如 `3;`，会预先填入行范围；在可视模式下会预先填入选区。在操作符之后，例如 `d;`，`;` 仍然重复上一次查找，`,` 则反向重复。

如果希望 `;` 在普通模式和可视模式下重复上一次查找，请从命令面板运行 **Open Keymap File**。新的 `keymap.json` 已包含这个对象，只需取消注释那一行；较早的 `keymap.json` 中没有它，请把整个对象添加到数组中：

```json
{
  "context": "Editor && (vim_mode == normal || vim_mode == visual) && !menu",
  "bindings": {
    ";": "vim::RepeatFind"
  }
}
```

保存文件并按 Escape。`:` 仍可进入命令模式，插入模式下仍可输入分号。在同一对象中添加其他绑定，即可自定义更多 Vim 快捷键。

## 使用 Helix 键位

设置 `"helix_mode": true` 即可使用 Helix 键位。在普通模式和面板中，先按 `Space W`，再按方向键可聚焦该方向的窗格，按 `Shift+H/J/K/L` 可与相邻窗格交换位置，按 `W` 可聚焦下一个窗格。在 Helix 模式中，`Ctrl+W` 后按 `Shift+H/J/K/L` 也会交换窗格。在 Vim 模式中，这些按键仍会移动窗格。

## 分享故障排查信息

运行 `worms: about` 或选择 **About Worms**。窗口显示版本号、提交 SHA 的缩写、操作系统名称和版本、CPU 架构，以及配置文件夹、日志文件、数据文件夹和扩展文件夹的路径。预览版本还会显示发布渠道。将鼠标悬停在提交或路径上可查看完整内容，点击文件夹按钮可在文件管理器中显示该路径。窗口中的链接可打开文档、发布说明、问题列表和许可证。

**Copy Details** 会把完整的版本号、提交、渠道、系统信息和路径复制到剪贴板，不会复制文件内容。分享前请检查路径中是否含有私人信息。

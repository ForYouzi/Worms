# 发布 Wiki

[English](https://github.com/ForYouzi/Worms/wiki/Publishing)

## 编辑源文件

只编辑源码仓库中的 `wiki/`。同时创建 `Topic.md` 和 `Topic-zh-CN.md`，确保章节、示例和事实一致。两种语言的页面必须互相链接，并在 `_Sidebar.md` 中各列出一次。

使用行内 Markdown 链接，例如 `[Home](https://github.com/ForYouzi/Worms/wiki/Home)`。链接文字中不要使用方括号。请勿使用引用式链接或直接粘贴 Wiki 网址。在 Wiki 网址后逐字填写去掉 `.md` 的文件名。不要使用相对路径、URL 编码、查询参数或片段。导航链接应放在代码示例之外。

提交拉取请求前，使用 Python 3 和 Git 运行 `script/test-wiki`。还需人工核对译文。

## 发布与验证

拉取请求只运行只读检查。向 `main` 推送后，**Publish wiki** 工作流会验证页面，并将 Git 跟踪的文件树发布到 Wiki 的 `master` 分支。页面未变时不会创建提交。请根据源码版本核对工作流结果和已发布的页面。

## 处理冲突

请勿直接编辑已发布的 Wiki，也不要强制推送。如果目标内容与上次记录的源版本不符，发布会停止。查看两边的提交历史，通过源码拉取请求保留意外的更改，核对差异后再批准新的基准版本。解决问题后，在 `main` 上重新运行工作流。

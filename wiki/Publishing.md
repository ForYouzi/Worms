# Publish the Wiki

[[简体中文|Publishing-zh-CN]]

## Edit the source

Edit only `wiki/` in the source repository. Create `Topic.md` and `Topic-zh-CN.md` together, with matching sections, examples and facts. Link the translations to each other and list both exactly once in `_Sidebar.md`. Use GitHub Wiki links such as `[[Home]]`. Run `script/test-wiki` with Python 3 and Git before opening a pull request. Check the translations by hand too.

## Publish and verify

Pull requests run read-only checks. After a push to `main`, the **Publish wiki** workflow validates the pages and publishes the tracked tree to the Wiki's `master` branch. Unchanged pages do not create a commit. Compare the workflow result and the published pages with the source revision.

## Recover from a conflict

Do not edit the published Wiki or force-push. If the destination differs from its last recorded source, publication stops. Inspect the two histories, preserve unexpected edits in a source pull request and review the mismatch before authorizing a new baseline. Rerun the workflow on `main` after resolving the cause.

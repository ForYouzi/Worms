# Languages and extensions

[简体中文](https://github.com/ForYouzi/Worms/wiki/Extensions-zh-CN)

## Install an extension

Open **Extensions** from the command palette. Search by language or theme, check the author and description, then choose **Install**. Return to the installed extension to check its version, apply an available update or uninstall it.

Worms has no Zed account or collaboration panel. Browsing, installing and updating public extensions requires a network connection but no sign-in. Git remotes, SSH hosts and services used by an extension can still ask for their own credentials.

## Compatibility

Registry requests identify the extension host as `Zed/1.35.0`. Language servers receive `Zed` and `1.35.0` during initialization. This is the upstream compatibility version, not the Worms release number. The host still checks the manifest schema and WebAssembly API version. An unused context server or slash command in an extension manifest does not require an AI panel to load the language server.

## Check language support

Open a file and check the language in the status bar. A grammar supplies highlighting. Completions and diagnostics usually require a separate language server. Some extensions download that server on first use. If highlighting works but completion does not, check the language server logs and any required toolchain before reinstalling.

## Choose a theme

Use the theme selector to preview editor colors. File icons have a separate selector. An extension can supply either kind of theme. See the [upstream extension reference](https://github.com/zed-industries/zed/tree/cb38974d3f5cce7decb41cb55cef34ee4ffad113/docs/src/extensions) for manifest and language server details.

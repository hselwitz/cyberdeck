<p align="center">
  <img src="cyberdeck/icon.png" width="104" height="104" alt="Cyberdeck app icon">
</p>

<h1 align="center">Cyberdeck</h1>
<p align="center"><strong>0.6.0 · Git in the workbench</strong> &nbsp; / &nbsp; macOS · Apple Silicon</p>

Cyberdeck is a native macOS workspace for developing software with AI agents. Open a repository to explore it immediately, ask an agent to work alongside you, or start a standalone task without choosing a repository.

## The Graphite workspace

- **Arrange the workspace.** Drag either divider to resize. Use ⌘⇧B to toggle the sidebar or ⌘⇧R to toggle the workbench beside the agent.
- **Start a standalone task.** Select **New task** for a fresh working folder outside your projects.
- **Resume a session.** Pick up a project from the sidebar with its prompts, tool results, and changes in view.
- **Browse files.** Select **Files** to explore the project tree. Click to preview, double-click to keep a tab open, or use ⌘P to find a file by name.
- **Search code.** In a local workspace, select **Search**, type a phrase and press Return. Click a match to jump to that line.
- **Make small edits.** Open a local text file and choose **Edit**. Changes autosave as you type. Undo and redo also update the file on disk.
- **Work with Git.** Click **±** to open the right workbench. Switch or create branches, browse history, fetch, pull and review outgoing commits before pushing.
- **Commit a session.** Choose **Commit…** to review preselected changes from the current session. Use **Auto commit**, preview and edit the generated message, or type your own. See [Git in the workbench](CYBERDECK.md#git-in-the-workbench).
- **Choose how to review.** Click **±** beside Terminal to open **Files Changed**. Use the curved arrow beside an unstaged block to undo that edit. Review defaults to **On demand**. Select **After agent runs** in projects where you want the review tab to open automatically.
- **Inspect the work.** Expand a tool call, open a file, or run a command in the integrated terminal. Compare edits in a split or unified diff.
- **Track a run.** Check the active folder, provider, session state, context usage, and reported cost without leaving the workspace.
- **Choose a model.** Connect a supported provider or configure an OpenAI-compatible endpoint. For code edits, choose a model that supports tool calls.

Cyberdeck keeps its own desktop preferences, sessions, and cache. It also reads project-level OpenCode instructions and plugins.

## Build and launch

This is a development build for Apple Silicon Macs. Install Xcode and select its developer tools, then make sure Git, Node.js with npm, and rustup are available. The build script installs Bun inside the checkout and bundles the agent service with the app.

```sh
git clone https://github.com/hselwitz/cyberdeck.git
cd cyberdeck
./cyberdeck/build.sh
open .cyberdeck/Cyberdeck.app
```

The first build needs network access. The resulting app is signed locally for development. For desktop-only changes, quit Cyberdeck and rebuild with `./cyberdeck/build.sh --desktop-only`.

## Try a first task

1. Click the project name or **Open project** at the top of the sidebar and choose **Add project**. You can browse files before sending anything.
2. Select a trusted repository, connect a provider, and choose a model. Keep API keys outside the checkout.
3. Try asking **“Find the entry point for this project and trace what happens at startup. Cite the files you read and leave them unchanged.”**
4. Expand the file reads in the timeline to check the explanation against the source.

[Setup and configuration](CYBERDECK.md) · [Test an agent edit](CYBERDECK.md#manual-verification) · [Architecture and extension points](cyberdeck/architecture.md)

## Attribution and licenses

Cyberdeck is an independent fork of [OpenCode v2.6.4](https://github.com/anomalyco/opencode/tree/v2.6.4). The agent runtime, provider integrations, tools, and Rust/Rune desktop foundation come from Anomaly and the OpenCode contributors.

- [OpenCode MIT license](LICENSE) · Copyright © 2025 opencode
- [Desktop MIT license](packages/desktop/LICENSE) · Copyright © 2026 Anomaly
- [JetBrains Mono SIL Open Font License](packages/desktop/apps/desktop/assets/fonts/JetBrainsMono-LICENSE.txt) · [Third-party notices](packages/desktop/THIRD_PARTY_NOTICES.md)

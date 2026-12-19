<p align="center">
  <img src="cyberdeck/icon.png" width="104" height="104" alt="Cyberdeck app icon">
</p>

<h1 align="center">Cyberdeck</h1>
<p align="center"><strong>0.2.0 · Graphite</strong> &nbsp; / &nbsp; macOS · Apple Silicon</p>

Cyberdeck is a native macOS workspace for developing software with AI agents. Open a repository, give an agent a task, and review its edits alongside the tool calls that produced them.

## The Graphite workspace

- **Resume a session.** Pick up a project from the sidebar with its prompts, tool results, and changes in view.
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

1. Start a new session. Click the project name below the prompt and choose **Add project**.
2. Select a trusted repository, connect a provider, and choose a model. Keep API keys outside the checkout.
3. Try asking **“Find the entry point for this project and trace what happens at startup. Cite the files you read and leave them unchanged.”**
4. Expand the file reads in the timeline to check the explanation against the source.

[Setup and configuration](CYBERDECK.md) · [Test an agent edit](CYBERDECK.md#manual-verification) · [Architecture and extension points](cyberdeck/architecture.md)

## Attribution and licenses

Cyberdeck is an independent fork of [OpenCode v2.6.4](https://github.com/anomalyco/opencode/tree/v2.6.4). The agent runtime, provider integrations, tools, and Rust/Rune desktop foundation come from Anomaly and the OpenCode contributors.

- [OpenCode MIT license](LICENSE) · Copyright © 2025 opencode
- [Desktop MIT license](packages/desktop/LICENSE) · Copyright © 2026 Anomaly
- [JetBrains Mono SIL Open Font License](packages/desktop/apps/desktop/assets/fonts/JetBrainsMono-LICENSE.txt) · [Third-party notices](packages/desktop/THIRD_PARTY_NOTICES.md)

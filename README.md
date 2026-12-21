<h1 align="center">
  <img src="cyberdeck/readme/wordmark.png" width="510" alt="Cyberdeck">
</h1>

<p align="center">
  <strong>An AI workstation for coding with agents, built for macOS.</strong><br>
  Apple Silicon · 0.7.1 · Workspace Awareness
</p>

<p align="center">
  <a href="#build-and-launch">Build and launch</a> ·
  <a href="CYBERDECK.md">User guide</a> ·
  <a href="cyberdeck/architecture.md">Architecture</a>
</p>

[![Cyberdeck in Graphite dark mode. The conversation sits beside the Rust diff for the Activity shortcut, with three files selected for commit and two other changes unchecked.](cyberdeck/readme/workspace.png)](cyberdeck/readme/workspace.png)

*Cyberdeck building Cyberdeck. This demo selects just the three files that add the Activity shortcut.*

## One shortcut, every project

Press **⌘⇧I** or click the live count in the status bar to open [Activity](CYBERDECK.md#live-activity). Approvals and questions come first. Below them, follow each agent’s current action, elapsed time, and recent tool calls. Press **Return** to jump into a session or **Escape** to get back to your code.

[![The Activity panel centered over Home. Tidepool needs approval, TBot is searching code, Moonrise is running tests, and Cyberdeck is editing its theme.](cyberdeck/readme/activity.png)](cyberdeck/readme/activity.png)

The sidebar shows sessions for the current project. Search **Home** to find work across projects and standalone tasks. When you’re in another app, click a [macOS notification](CYBERDECK.md#macos-notifications) to open the conversation.

## From prompt to commit

- **Start in the right place.** Use the [right workbench](CYBERDECK.md#right-workbench) to browse files, search code (⌥⌘F), or open a terminal before sending a prompt. Pick a worktree for a new session (⌘T), or start a **Standalone task** in a fresh folder.
- **Edit alongside the agent.** Press ⌘P to open a local file and choose **Edit**. When an agent reports an edit to [the same file](CYBERDECK.md#working-in-the-same-file), Cyberdeck marks it in the file tree and pauses autosave. You can keep typing while the agent works.
- **Check the diff.** Click **Review** on the **Changed files** card to open the Git workbench at the first file. Compare edits side by side or inline and undo individual unstaged blocks.
- **Commit one session at a time.** [Changes](CYBERDECK.md#git-in-the-workbench) shows the whole checkout by default and preselects edits it can match to the session. Check individual blocks or files, write or generate a message in the commit bar, then choose **Commit** to save it locally.

## Build and launch

You’ll need an Apple Silicon Mac, Xcode with its developer tools selected, Git, Node.js with npm, and rustup. The first build needs network access.

```sh
git clone https://github.com/hselwitz/cyberdeck.git
cd cyberdeck
./cyberdeck/build.sh
open .cyberdeck/Cyberdeck.app
```

The script installs Bun inside the checkout, bundles the agent service, and signs the app locally for development. For desktop-only changes, quit Cyberdeck and run `./cyberdeck/build.sh --desktop-only`.

### Take it for a spin

Choose **Open project → Add project** in the window header and open this checkout. [Connect a provider](CYBERDECK.md#configuration) or configure an OpenAI-compatible endpoint. Pick a model that supports tool calls and ask it to trace the shortcut from the demo.

> Trace what happens when I press ⌘⇧I. Where does Cyberdeck decide which sessions need my attention? Show me the Rust files and leave them unchanged.

Expand the file reads to check the answer against the source. When you’re ready to try an edit, the [walkthrough](CYBERDECK.md#manual-verification) uses a disposable Git repository.

Cyberdeck keeps its own preferences, sessions, and cache. It reads project-level OpenCode instructions and plugins, so open projects you trust and keep API keys outside the checkout.

## Attribution and licenses

Cyberdeck is an independent fork of [OpenCode v2.6.4](https://github.com/anomalyco/opencode/tree/v2.6.4). The agent runtime, provider integrations, tools, and Rust/Rune desktop foundation come from Anomaly and the OpenCode contributors.

- [OpenCode MIT license](LICENSE) · Copyright © 2025 opencode
- [Desktop MIT license](packages/desktop/LICENSE) · Copyright © 2026 Anomaly
- [JetBrains Mono SIL Open Font License](packages/desktop/apps/desktop/assets/fonts/JetBrainsMono-LICENSE.txt) · [Third-party notices](packages/desktop/THIRD_PARTY_NOTICES.md)

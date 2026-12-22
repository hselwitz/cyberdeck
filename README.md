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

[![Cyberdeck in Graphite dark mode. The conversation sits beside the Rust diff for the Activity shortcut, with three files selected for commit and two other changes unchecked. The sidebar shows an agent in another project waiting for permission.](cyberdeck/readme/workspace.png)](cyberdeck/readme/workspace.png)

*Cyberdeck building Cyberdeck, in a staged demo. This review selects just the three files that add the Activity shortcut.*

## See what the agent changed, right in the code

Open a file and marks beside the line numbers show what differs from your last commit. Teal is the agent in this conversation. Gray is everything else, including you. Click a mark to see the old lines and **Undo** just that change, or press **⌥⌘↓** to jump to the next one.

[![A Rust file open beside the conversation that changed it. A teal mark on line 62 is open, showing the line as it was before the agent's change and an Undo button.](cyberdeck/readme/workbench.png)](cyberdeck/readme/workbench.png)

Click in the text and [start typing](CYBERDECK.md#editing-and-review). Changes save as you go. If an agent edits the same file, its work appears around your cursor, and unsaved typing is never overwritten.

## Answer every agent from one place

Press **⌘⇧I** or click the live count in the status bar to open [Activity](CYBERDECK.md#live-activity). Approvals and questions come first, with the command in view. Press **A** to allow it once or **D** to deny it. Below them, follow each agent’s current action, elapsed time, and recent tool calls.

[![The Activity panel over a finished session. Tidepool asks to run a command, with buttons to allow or deny it. TBot is searching code, Moonrise is running tests, and Cyberdeck is checking code.](cyberdeck/readme/activity.png)](cyberdeck/readme/activity.png)

Press **⌘⇧J** to go straight to the next waiting agent. When you’re in another app, click a [macOS notification](CYBERDECK.md#macos-notifications) to open the conversation.

## Start anything from Home

**Home** shows your tasks beside your projects, and which agents are working or need you. Ask for something and it gets a folder of its own, or pick a project to work there. Requests that need you open in place.

[![Home. A box to start work sits above three finished tasks. Four projects are listed on the right, and Tidepool is waiting for permission to run a command.](cyberdeck/readme/home.png)](cyberdeck/readme/home.png)

## From prompt to commit

- **Find your way around.** Use the [right workbench](CYBERDECK.md#right-workbench) to browse files, open one by name (⌘P), search code (⌥⌘F), or open a terminal before sending a prompt. Pick a worktree for a new session (⌘T).
- **Check the diff.** Click **Review** on the **Changed files** card to open the diff at its first file. Compare edits side by side or inline and undo individual unstaged blocks.
- **Commit one session at a time.** [Changes](CYBERDECK.md#git-in-the-workbench) shows the whole checkout and preselects edits it can match to the session. Check individual blocks or files, write or generate a message, then choose **Commit** to save it locally.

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

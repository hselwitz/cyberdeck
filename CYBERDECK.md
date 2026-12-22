# Cyberdeck 0.7.1 · Workspace Awareness

Native Apple Silicon development build, based on [OpenCode v2.6.4](https://github.com/anomalyco/opencode/releases/tag/v2.6.4) at `a448ad5c1c124f63b3395a2099a9f19269282247`. See [architecture and extension points](cyberdeck/architecture.md).

## Project navigation

Click the project name or **Open project** in the window header. Select a local folder or choose **Add project**. Files, code search and the terminal work before you send a message. Opening or switching projects leaves session history unchanged. Unsent work appears under Drafts. The first send starts the conversation. Select the sidebar layout in Settings → Preferences if you use horizontal tabs.

- **Layout** — Drag either divider to resize. Use the top-left sidebar button (⌘⇧B) or the top-right workbench button (⌘⇧R) to hide and reopen each pane.
- **New task** opens a blank composer with its own persistent folder in `~/Library/Application Support/Cyberdeck/data/opencode/scratch/`. Hover over the project name for the full path. Each click creates a folder, even if you never send a message. This sets the working directory and does not sandbox the agent. Use the left sidebar to resume previous conversations.
- **New session** (⌘T) starts a conversation in the current project. The left sidebar keeps your conversations in view while you browse files. Use its magnifying glass (⇧⌘F) to search sessions. Home, Automations and Settings are beside New task in the footer.

## Image generation

Ask any agent with tool access to “use imagegen to create a pixel-art rocket and save it to assets/rocket.png” or “use imagegen to change the rocket in assets/rocket.png to orange and save a new copy.” Include a destination to keep the result in your project. Otherwise Cyberdeck saves it in session temporary storage.

Cyberdeck routes `generate_image` through the Codex CLI bundled with ChatGPT for macOS. Keep ChatGPT in /Applications and sign in to Codex with ChatGPT. Each job uses your Codex allowance and sends the image brief and supplied references to a separate, temporary Codex session. Codex also keeps its generated PNG under `~/.codex/generated_images`. Your conversation can use a different provider.

**ChatGPT Auto** is the only verified option. Ask for quality, aspect ratio and resolution in the prompt as preferences. Codex chooses the renderer. Cyberdeck ignores provider image defaults, rejects named models and stops if ChatGPT sign-in or generation fails. It never switches to an API key for this tool. Existing tool and file permissions apply.

## Right workbench

Click **Files** at the top right to browse the project. Click a folder to expand it, click a file to preview it, or double-click to keep it open. Editing it also keeps the tab. Closing the last file in an otherwise empty workbench returns to the tree.

- **Files** toggles the navigator beside an open document. Pin it to keep it open as you select files. Drag its inner edge to resize it. Cyberdeck remembers the pin per checkout. In a compact workbench the tree fills the pane until you choose a file or press Escape. Widen the workbench to see a pinned tree again.
- **Filter files** narrows the tree by filename. Use the magnifying glass above the filter or press ⌘P for quick open. The refresh button reloads the tree. Local workspaces remember expanded folders and source scroll positions.
- **Find in files** (⌥⌘F) is the magnifying glass next to **Files**. Enter text and press Return to search the local workspace. Select a result to jump to its line. Reopen Find in files to return to your results. Search uses macOS Git with case-insensitive literal matching, standard ignore rules, a 100-line limit and a 4 MiB output limit. Searches stay local and do not attach files to a prompt.
- **Changes** opens the review list and diff in the same workbench. Select the document tab to return to your file. **Terminal** is at the far right of the window header.

## Editing and review

Open a local code file and click in the text to start typing there. The editor keeps your place, colors and wrapping, matches brackets, follows the file's indentation, and places extra cursors with ⌘-click. Each change writes to disk, including undo (⌘Z) and redo (⇧⌘Z). Press **Esc** or choose **Done** to go back to reading, where you can select text and comment on lines. ⌘F searches from either one. Files with a rendered view, such as Markdown, keep **Preview** and **Edit** buttons. Use the **…** menu for **Open in**, **Copy path**, and Finder. **Files** works while reading and editing. The built-in editor supports regular UTF-8 files up to 512 KiB in local workspaces and tasks. Links and Git metadata are protected. When an agent changes the file, the editor takes the change in and keeps your cursor on the same text; ⌘Z undoes it like any edit. If you both changed the same lines, you [pick a version](#working-in-the-same-file).

Marks beside the line numbers show what differs from the last commit, while reading and while editing. A bar marks lines that were added or changed. A dot marks a place where lines were removed. Teal means the agent in this conversation made the change with its edit tools; gray is everything else, including your typing, shell commands and other conversations. An agent's change turns gray when you edit it.

![A Rust file open beside the conversation that changed it. A teal mark on line 62 is open, showing the line as it was before the agent's change and an Undo button.](cyberdeck/readme/workbench.png)

- Click a mark to see the lines as they were. In the editor, a click on the marked line's number works too. **Undo** restores that change alone. In the editor, ⌘Z brings it back. While reading, choose **Put it back** before you close the popup.
- Staged changes show **Staged** instead of **Undo**. Undo also waits while an agent is editing the file or while saving is paused.
- Press ⌥⌘↓ or ⌥⌘↑, or use the arrows in the toolbar, to go to the next or previous change. After the last change it starts again at the first.
- New files that Git doesn't track yet have no marks. Use **View diff** or **Changes** to review a whole file.

Click **Changes** beside Terminal to review the checkout, even before sending a prompt. Its number is the count of changed files. The panel opens on the first text file this conversation changed, or on the first in the list when it changed none. In a conversation, **Review** on the **Changed files** card opens the first reported file. If the card is hidden, enable **Settings → Timeline → Changed files**. **View diff** in a file tab opens the same review. In a narrow pane this button reads **Diff**. Changes updates automatically while open. Finishing a run keeps your current tab in place.

- Choose **Git changes** in the review source menu. The tree and diff include manual edits, agent edits and staged work. Switch between unified and split layouts with the controls above the diff.
- Click the curved arrow to the left of a changed block to undo just that block immediately. **Redo** in the footer restores the last edit if the file still matches. **Done** clears that option. Restoring a deleted file does not offer Redo.
- **Edit** opens the file on disk. **Revert file** asks before restoring all unstaged text in the selected file, including manual changes. Staged changes stay in the Git index. For a new file, use the trash icon in **Changes**.
- Undo supports local tracked text files. Branch and conversation comparisons remain read-only. An edit that overlaps staged work or no longer matches the working tree must be reviewed in Git.

### Working in the same file

In **Files**, a pulsing teal dot marks a file an agent is editing. Amber indicates a pending request. Open the file and click the session name in the toolbar to go to the conversation. The Git marker stays visible alongside the dot.

While an edit is pending or running, you can keep typing. Cyberdeck holds your changes in this window and pauses disk writes for that file. When the agent finishes, your changes and its changes are combined line by line and saved.

If you both changed the same lines, saving stays paused and those lines get a yellow mark. Click the mark, or choose **Show both versions**, then **Keep mine** or **Use agent's**. To mix the two, edit the lines first and keep yours. Saving goes on once every mark is settled. **Copy my text** and **Discard edits and reload** are there if you would rather start from the file on disk. Text that isn't saved yet is held in memory and will be lost on quit.

These indicators use paths reported by edit, write and patch tools. A shell command or an external editor can change a file without reporting its target in advance. Cyberdeck checks the saved version before replacing a file.

## Git in the workbench

The branch name in the window header opens the branch picker for the current checkout. **Run session in** below a new prompt chooses the worktree for that session. Open **Changes** to see Git status in the workbench. The arrows count commits ahead of and behind its last fetched upstream. The left end of the status bar shows the changed files and the same arrows, and opens Changes. **Fetch** updates the remote information.

- Click the branch name to search local and remote branches. Select a remote branch to track it locally. Type a new name and choose **Create & switch** to keep the current edits on a new branch. Switching to another existing branch requires a clean checkout.
- Open **History** to browse commits in groups of 50. Click a commit to read its message, file summary and patch. A long patch preview shows its first 400 lines.
- In **Changes**, check a block beside its first changed line. Check a file in the tree or diff header to include the whole file. A dash means part of the file is selected. The bottom checkbox controls all eligible blocks in the current scope.
- **Changes** shows the whole checkout by default. Cyberdeck preselects blocks it can match to completed tool edits and editor saves in the current conversation. In a wide workbench, the file list groups matching files under **This session** and the rest under **Other changes**. With a file row focused, press J or K to move between files and X to include or exclude the open file. A new folder is one row until you press it, which lists the files inside. A dash without a checkbox marks a binary, linked or mode change, which needs Git in the terminal.
- Turn on **This session** to narrow the diff to matching blocks, even within a shared file. Other selections are excluded from the commit until you clear the filter. Drafts and sessions with unavailable history show all changes for manual selection.
- Switch between conversations without losing your selection. While Cyberdeck is running, each conversation remembers its own filter and checked blocks for that checkout, even if you cleared every checkbox. On return, Cyberdeck checks the current diff and leaves new or modified blocks unchecked.
- New files have one checkbox each, including empty files, images and other binaries. Click a filename to review it. Supported images up to 32 MiB have an inline preview. Other binaries show their size and a fingerprint.
- **This session** preselects a new file only when the recorded creation and edits account for its current contents. If another writer changed the file, or it came from a shell command or older session without a matching record, clear **This session** and check the file manually.
- Use **Stage** (+) or **Unstage** (−) on a new file to change Git’s staging area. The checkbox independently controls whether the workbench commits that file. You can commit a checked file without staging it first.
- To undo a new file, click its trash icon and confirm **Move to Trash**. Cyberdeck unstages the file if necessary. Choose **Restore** in the workbench to put it back with its previous staging, or recover the file later from Finder’s Trash. If the staged copy differs from disk, resolve the two versions in Git first.
- Check the block and file counts in the commit bar. Type a message or choose **Generate** and edit the suggestion. Choose **Commit** or press Return in the message field to commit locally. With an empty message, **Auto commit** generates a message and commits locally in one step. Both generation options send selected paths and patch text (up to about 32 KB) to the selected model through the local service. For new binary files, generation uses the path and size and omits the contents. Type your own message to skip generation. If generation fails, review the local suggestion and click **Commit** to proceed.
- **Pull** allows a fast-forward on a clean checkout. **Push…** checks the remote and shows the branch's outgoing commits from every session. Open any commit to inspect it. **Push commits** confirms the operation. For a new branch, **Publish…** previews the destination and commits new to that remote. Publishing prefers origin, otherwise the sole remote.

Cyberdeck leaves unrelated staged changes in place. Overlapping staged edits can block a commit. Shell edits, missing or incomplete tool records, and edits that cannot be matched exactly may need manual selection. Clear **This session** to see excluded work. As files change, unchanged blocks keep their checkboxes. New or modified blocks stay unchecked during review. Use Terminal or the agent for conflicts, edits to tracked binaries, symlinks, mode changes, or large diffs beyond the 8 MiB read limit.

## Live activity

Open **Activity** at the bottom of the sidebar or press ⌘⇧I. With the sidebar hidden, use the pulse icon in the window header. Select a row to open its workspace and conversation. Use ↑ and ↓ to move, Return to open, and Escape to return to what you were doing.

**Needs you** puts pending approvals and questions first, and shows each one in full so you can answer it there. Press A to allow a command once, D to deny it, or a number to pick an answer. After an answer, the next request is selected and these keys pause for a moment, so a stray press can't answer it. A command too long to show has to be allowed in its conversation. Secrets, longer forms and automation approvals are answered there too. **Allow always** is in the menu beside **Allow once** on a conversation's permission card.

Press ⌘⇧J anywhere to go straight to the next waiting agent. The sidebar lists waiting agents from every project, with a project icon on those from another one.

The count includes these waiting sessions. **Working** shows the current action and elapsed time when available. A session with several subagents counts once. **Recent** keeps up to eight results from the past 24 hours on the connected service.

In the conversation list, amber means input is needed and a pulsing teal dot means work is in progress. An unread success is green, a failure is red and an interrupted run is muted. Viewing the result clears its unread marker. A quiet row has no activity indicator. When a task is open, the sidebar and session search show tasks together.

The current action can name a file, test run, build, Git inspection or code search. After a successful run, Activity and the area above the prompt can show the files changed and counts of successful tools. In a local Git checkout, **View changes** opens the current Git diff at the first reported file. If the file falls outside **This session**, Cyberdeck shows all changes so you can see the requested file.

Summary details are available for recent runs observed in this window. They clear on restart. A run without reported tool activity has no extra summary.

### macOS notifications

Open **Settings → Notifications** to choose alerts for completions, failures, permission requests and questions. These apply when Cyberdeck is in the background. Enable **Background sessions** to also receive the selected alerts while working elsewhere in Cyberdeck. The session you are viewing and its subagents stay quiet. Click a notification to open the conversation.

Disable **Message previews** to hide response text, error details and request choices. The project and session name can still appear. If alerts are silent, check Cyberdeck in macOS **System Settings → Notifications** and check Focus.

## Graphite workspace

**Home** has a box to start work, your tasks and your projects. The sidebar stays hidden there. Click **Cyberdeck** in the title bar to go back to where you were. Until you have a task or a project, Home shows only the box and **Add project**.

- **Start.** Type and press Return to start a task, which gets a folder of its own outside your projects. Use the menu under the box to start in a project instead. **Add files** and **Options** open the full composer with your words in it.
- **Tasks.** Each shows the last thing the agent said and the newest file in its folder. Click the file to open it beside the task.
- **Projects.** They stay in alphabetical order. Each shows sessions that need you, failed, are working or have just finished, and otherwise the one you left off in, with its uncommitted file count. A project you haven't opened in Cyberdeck appears while one of its agents is working or waiting.

A waiting request opens where it stands, so you can answer without leaving Home. Click a project’s tile or name for all of its sessions, and the arrow beside its name to go back. **Search sessions** (⇧⌘F) covers every project. Inside a workspace, the sidebar and session search stay scoped to the project. Command-O searches projects and sessions.

The window header keeps the project and workbench controls available when you hide either pane. A local draft also offers **Open file**, **Find in files** and **Terminal** when there is room. Horizontal tabs remain available under Settings → Preferences.

The session title shows the current run state. Click **CTX** in the bottom status bar for the token breakdown. The meter includes cost when the provider reports spend. For supported subscription providers, the rings in the sidebar show the amount used. Click them for reset times.

A faint dot grid sits behind Home, the new session page and the margins of a conversation. It fades out before the text, and goes when the conversation fills its panel. On a new session in a large enough window, the dots also draw the project’s icon in its color.

Graphite starts in dark mode. Use Settings → Appearance to switch to light mode, choose another palette or customize fonts. SF Pro is the default interface typeface on macOS. JetBrains Mono is bundled for code, with its SIL license in the app resources. Set Terminal Font to JetBrains Mono for the same face in the terminal. The upstream wordmark interaction is accessible with `open ~/Applications/Cyberdeck.app --args --upstream-wordmark` after quitting.

## Launch and develop

Open Cyberdeck in your Applications folder or run `open ~/Applications/Cyberdeck.app`. In a new session, click the project name in the header and choose **Add project**. Check the path, branch, agent and model before sending. The app may create a Default Project on first launch. Command-O searches known projects and sessions.

Build from the repository root on an arm64 Mac with Xcode selected, Git, Node/npm and rustup. The first build needs network access for Cargo, Git dependencies, Zig/Ghostty, the provider catalog and Bun packages. This Mac already has the prerequisites. On another Mac install Rust via rustup with a minimal profile. The desktop toolchain file selects Rust 1.99.1. The script installs Bun 1.4.4 under the ignored .cyberdeck directory and uses both workspace lockfiles.

```sh
./cyberdeck/build.sh
open .cyberdeck/Cyberdeck.app
```

Quit the installed app first. Both bundles use the same profile and single-instance lock. After desktop-only edits run `./cyberdeck/build.sh --desktop-only`. For service or dependency changes run the full build. To install after quitting Cyberdeck, run

```sh
mkdir -p ~/Applications
ditto .cyberdeck/Cyberdeck.app ~/Applications/Cyberdeck.app
codesign --verify --deep --strict ~/Applications/Cyberdeck.app
open ~/Applications/Cyberdeck.app
```

The build script disables Rust incremental compilation and debug information to limit disk use. Unchanged dependencies remain cached, but edits can take longer to recompile. For faster iteration with source line numbers, run `CARGO_INCREMENTAL=1 CARGO_PROFILE_DEV_DEBUG=line-tables-only ./cyberdeck/build.sh --desktop-only`. To reclaim the Rust build cache after installing, run `(cd packages/desktop && cargo clean)` from the repository root. The installed app runs independently of that cache.

The bundle is ad-hoc signed for local development. It includes the native debug binary, icons, notices and arm64 agent CLI. It skips the optional browser-hosted Web UI. Browser and Office engines can download separately on demand. The playground footer is hidden. Run Cargo commands inside packages/desktop. Raw Cargo runs without the build script's identity flags are upstream development runs and use different storage. Upstream debug builds emit unused-code and compact-unwind warnings. This workflow reproduces a working local app, with no guarantee of identical bytes across builds.

## Configuration

The bundle ID is `dev.cyberdeck.desktop`. The native application uses `~/Library/Application Support/Cyberdeck` as its Rune root. Desktop preferences and tabs live in `data/rune-opencode/opencode.sqlite`, server sessions in `data/opencode/opencode.db`, and service registration in `state/opencode/service.json` beneath that root. Keep service registration private. The agent cache is under `~/Library/Caches/Cyberdeck`. The background service can outlive the window. Use the service setting to change that behavior.

The global configuration is `~/.config/cyberdeck/opencode/opencode.json`. Project-level OpenCode files and plugins remain compatible and can override global choices. Inspect project instructions and plugins before trusting new checkouts. The desktop model picker can remember a selection independently of the configured model.

Connect a provider from the app or use the private global configuration. This optional OpenRouter example reads a key from a file accessible only to your account. Never commit a key.

```json
{
  "model": "openrouter/openai/gpt-5-mini",
  "providers": {
    "openrouter": {
      "settings": { "apiKey": "{file:../openrouter.key}" }
    }
  }
}
```

For a compatible service, replace the illustrative URL and model ID below. Omit apiKey for an unauthenticated endpoint. The same adapter accepts a local inference server's base URL. No local inference is configured here. See [upstream provider recipes](https://opencode.ai/docs/providers/).

```json
{
  "model": "gateway/my-model",
  "providers": {
    "gateway": {
      "name": "Gateway",
      "package": "@opencode/ai/providers/openai-compatible",
      "settings": {
        "baseURL": "https://gateway.example/v1",
        "apiKey": "{file:../gateway.key}"
      },
      "models": { "my-model": { "name": "My model" } }
    }
  }
}
```

## Manual verification

Create a disposable fixture from Terminal and open the printed folder via Add project.

```sh
demo=$(mktemp -d)
git init -q "$demo"
printf 'export function double(n) { return n + 1 }\n' > "$demo/double.mjs"
git -C "$demo" add double.mjs
git -C "$demo" -c user.name=Cyberdeck -c user.email=test@example.org commit -qm 'test: initial fixture'
echo "$demo"
```

Before sending anything, open **Files** in the top right and select `double.mjs`. Press ⌥⌘F, search for `n + 1` and select the match. Check that ⌘P finds the same file and **Terminal** starts in the fixture directory. Widen the workbench, pin the tree and drag its divider. Narrow the workbench and reopen **Files**. Press Escape to return to the source. Hide and reopen each pane. Check that the document stays open and the sidebar still shows conversations. Select **New task** and confirm the fixture files disappear. Switch back using the folder name and confirm the file returns.

Click in the code, change the constant and verify the file from Terminal without leaving the editor. Check undo and redo. In **Files Changed**, undo the block using its arrow, choose **Redo**, then confirm **Revert file**. Verify that Git reports a clean tree. Leave Files Changed open and edit the file in Terminal. Confirm the diff updates, then restore the original text.

Select a tool-capable model and Build. Ask it to read double.mjs and edit only that file so double returns twice its input, without shell commands. Confirm that the current tab stays open when the session becomes idle. Open **Files Changed**. Check that the matching block is selected, then toggle **This session** to filter the diff. Inspect the tool results and edited source before running it.

```sh
(cd "$demo" && node --input-type=module -e '
import {double} from "./double.mjs"
import assert from "node:assert/strict"
for (const n of [0,-3,7,1.5]) assert.equal(double(n), 2*n)')
```

Quit and relaunch. Check that the session and tool results return.

### Background activity

With two disposable projects and a task, run a short command in one project, leave a permission request open in the other and ask the task to use the question tool. Keep the first project’s editor or terminal focused. Both requests should appear above the command in Activity. Each sidebar and session search should still show only its own conversations.

Hide the sidebar and open Activity from the header. Press Escape and check that focus returns to the same pane. Reopen it, select a request with the arrow keys, then press Return. Answer the request and watch the live count change. A question from a linked child should appear once under its parent.

Let one run finish in the background. Open its result and check that the green dot clears. Stop a second run and check for **Stopped** in Activity. A failed execution should have a separate red **Failed** label. Check again after relaunching.

### Workspace awareness

In a disposable checkout that asks before edits, leave a file open for editing and start an agent edit of the same file in a second session. Check the explorer dot and toolbar. Type a line while approval is pending and verify it stays off disk. Deny the edit and verify your line saves. Repeat with approval and verify both changes are on disk. Then type on the line the agent is about to change, approve, and settle it with **Show both versions**. Follow **View changes** to the file in Git review.

Enable **Background sessions** and switch to another workspace. Check the selected alerts for a question, permission, completion and failure. Verify that focus stays in the current workspace until you open an alert. Restore the original notification preferences.

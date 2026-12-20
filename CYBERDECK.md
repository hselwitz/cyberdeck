# Cyberdeck 0.6 · Git in the workbench

Native Apple Silicon development build, based on [OpenCode v2.6.4](https://github.com/anomalyco/opencode/releases/tag/v2.6.4) at `a448ad5c1c124f63b3395a2099a9f19269282247`. See [architecture and extension points](cyberdeck/architecture.md).

## Project navigation

At the top of the sidebar, click the project name or **Open project**. Select a local folder or choose **Add project**. Files, code search and the terminal work before you send a message. Opening or switching projects leaves session history unchanged. Unsent work appears under Drafts. The first send starts the conversation. Select the sidebar layout in Settings → Preferences if you use horizontal tabs.

- **Layout** — Drag either divider to resize. Use the top-left sidebar button (⌘⇧B) or the top-right workbench button (⌘⇧R) to hide and reopen each pane.
- **New task** opens a blank composer with its own persistent folder in `~/Library/Application Support/Cyberdeck/data/opencode/scratch/`. Each click creates a folder, even if you never send a message. This sets the working directory and does not sandbox the agent. Use **Sessions** to resume previous conversations.
- **Files** shows the workspace tree and Git change markers. Click a folder to expand it, click a file to preview, or double-click to keep it open. Click the folder heading to refresh. Press ⌘P for quick open. The local workspace remembers expanded folders and source scroll positions. An explicit search jump takes priority.
- **Search** runs a case-insensitive literal search with macOS Git in the workspace directory. Press Return to search. Standard ignore rules apply. The first 100 matching lines are shown, with a 4 MiB output limit. Select a result to highlight the line. Searches do not call a model or attach files to a prompt.
- **Sessions** returns to the conversation list. Click the compose icon beside Search sessions to start a new conversation. Cyberdeck remembers the Files or Sessions choice per project. Search text is temporary. Open **Terminal** with the icon next to the project name. Home, Automations and Settings are beside New task in the footer.

## Editing and review

Open a local file and choose **Edit** for plain text with line numbers. Each change writes to disk, including undo (⌘Z) and redo (⇧⌘Z). **Preview** returns to the original viewer. Use **Open options** for an external editor. The built-in editor supports regular UTF-8 files up to 512 KiB in local workspaces and standalone tasks. Links and Git metadata are protected. If another writer changes the file, autosave pauses. Copy your pending text before choosing **Discard edits and reload** or quitting.

Click **±** beside Terminal to open **Files Changed**, even before sending a prompt. **Diff** in a file tab opens the same review. Click **On demand** at the bottom to switch that checkout to **After agent runs**. This opens the review tab when the active session finishes. Both preferences let the agent continue without waiting for review.

- Choose **Git changes** in the review source menu. The tree and diff include manual edits, agent edits and staged work. Switch between unified and split layouts with the controls above the diff.
- Click the curved arrow to the left of a changed block to undo just that block immediately. **Redo** in the footer restores the last edit if the file still matches. **Done** clears that option. Restoring a deleted file does not offer Redo.
- **Edit** opens the file on disk. **Refresh** reloads a stale review. **Revert file** asks before restoring all unstaged text in the selected file, including manual changes. Staged changes stay in the Git index. New files are never deleted by these controls.
- Undo supports local tracked text files. Branch and conversation comparisons remain read-only. An edit that overlaps staged work or no longer matches the working tree must be reviewed in Git.

## Git in the workbench

Open **±** beside Terminal or **Changes** above a file in the right workbench. The branch name shows the current checkout. The arrows count commits ahead of and behind its last fetched upstream. **Fetch** updates the remote information.

- Click the branch name to search local and remote branches. Select a remote branch to track it locally. Type a new name and choose **Create & switch** to keep the current edits on a new branch. Switching to another existing branch requires a clean checkout.
- Open **History** to browse commits in groups of 50. Click a commit to read its message, file summary and patch. A long patch preview shows its first 400 lines.
- Choose **Commit…**. **This session** checks matching uncommitted blocks from completed tool edits and the session's built-in editor saves across the conversation. Expand a file to review or toggle individual blocks. **All changes** reveals other edits without checking them. Returning to **This session** removes outside selections. Before the first prompt, use **All changes** and select what to commit.
- Leave the subject blank and choose **Auto commit** to generate it and commit locally. **Preview** generates an editable subject first. Both send selected paths and patch text (up to about 32 KB) to the selected model through the local service. Type your own message to skip generation. If generation fails, review the local suggestion and click **Commit** to proceed.
- **Pull** allows a fast-forward on a clean checkout. **Push…** checks the remote and shows the branch's outgoing commits from every session. Open any commit to inspect it. **Push commits** confirms the operation. For a new branch, **Publish…** previews the destination and commits new to that remote. Publishing prefers origin, otherwise the sole remote.

Cyberdeck leaves unrelated staged changes in place. Overlapping staged edits can block a commit. Shell edits, missing or incomplete tool records, and edits that cannot be matched exactly may need manual selection. Check **All changes** for excluded work. After changing files elsewhere, use **Refresh** to recalculate the selection. Use Terminal or the agent for conflicts, binary files, symlinks, mode changes, or large diffs beyond the 8 MiB read limit.

## Graphite workspace

Inside a project the sidebar and session search show only that project’s sessions. Use Home or Command-O to switch across projects and general tasks. Use the sidebar toggle for focus or switch back to tabs in Settings → Preferences. A new session shows the current folder, Git branch when available, and configured provider. The project shortcuts appear when there is room. Use Open file or Terminal in the sidebar. The top-right panel toggle opens the inspector. Choose Review for real changes, context for usage, or a tool row to expand its details.

Graphite is the default dark theme. Settings → Appearance retains alternative palettes and custom fonts. SF Pro is the default interface typeface on macOS. JetBrains Mono is bundled for code, with its SIL license in the app resources. Set Terminal Font to JetBrains Mono for the same face in the terminal. The upstream wordmark interaction is accessible with `open ~/Applications/Cyberdeck.app --args --upstream-wordmark` after quitting.

## Launch and develop

Open Cyberdeck in your Applications folder or run `open ~/Applications/Cyberdeck.app`. In a new session, click the project name below the prompt and choose **Add project**. Check the path, branch, agent and model before sending. The app may create a Default Project on first launch. Command-O searches known projects and sessions.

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

The verified user configuration references a mode-600 file at `~/.config/cyberdeck/openrouter.key`. Rotate that copy to change the active credential. Never commit a key. A new installation can instead connect an existing provider from the app. The following is an optional example for the private global configuration.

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

Before sending anything, open **Files** and select `double.mjs`. Search for `n + 1` and select the match. Check that ⌘P finds the same file and **Terminal** starts in the fixture directory. Drag both dividers and hide and reopen each pane. Check that the document stays open. Select **New task** and confirm the fixture files disappear. Switch back using the folder name and confirm the file returns.

Choose **Edit**, change the constant and verify the file from Terminal without leaving the editor. Check undo and redo. In **Files Changed**, undo the block using its arrow, choose **Redo**, then confirm **Revert file**. Verify that Git reports a clean tree. Toggle **After agent runs** for this fixture and confirm that other projects retain their own preference.

Select a tool-capable model and Build. Ask it to read double.mjs and edit only that file so double returns twice its input, without shell commands. Check that Files Changed opens when the session becomes idle. Inspect the tool results and edited source before running it.

```sh
(cd "$demo" && node --input-type=module -e '
import {double} from "./double.mjs"
import assert from "node:assert/strict"
for (const n of [0,-3,7,1.5]) assert.equal(double(n), 2*n)')
```

Quit and relaunch. Check that the session and tool results return. On this Mac the installed app completed both read and edit with GPT-5 Mini through OpenRouter, passed the four checks, restored the session and opened the Cyberdeck branch. Other providers and platforms were not exercised.

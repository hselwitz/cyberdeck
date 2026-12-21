# Architecture and upstream maintenance

Cyberdeck 0.7.1 keeps the v2.6.4 process boundary. The native Rust/Rune window talks to the bundled OpenCode service. Paths below start in packages/.

## From prompt to edit

1. **Desktop.** desktop/apps/desktop/src/main.rs establishes per-user paths before Rune starts. The shell, Home, project picker, settings and transcript share the mark in `crates/opencode-ui/src/brand.rs`. The Graphite light and dark palettes live in `apps/desktop/assets/themes.json`. The settings feature persists appearance choices. The original theme and other themes remain selectable. Graphite adds workspace controls and session status in shell/view/graphite.rs. See the [Rune wiring guide](../packages/desktop/ARCHITECTURE.md).
2. **Connection.** desktop/apps/desktop/src/workspace/servers/sidecar finds the bundled opencode-cli, resolves its version, and spawns or adopts a managed service. shell_env.rs reapplies the Cyberdeck roots after login-shell discovery. The service registration and desktop single-instance lock must stay separate from upstream. Never point both at a shared database.
3. **API.** cli/src supplies the executable. server/src/api.ts, routes.ts, handlers/, auth.ts and event-feed.ts expose requests and updates. protocol defines shared contracts. desktop/crates/opencode-kit and opencode-runtime connect the UI to server state. Keep server authorization and permission checks in the request and execution paths.
4. **Execution.** core/src/agent.ts defines agent behavior. session/prompt.ts and session/runner/ turn instructions, history and tools into model calls. session/run-coordinator.ts serializes work per key. session/context.ts, instructions.ts, history.ts, context-usage.ts and compaction.ts govern context and reduction. Preserve tool-call and result ordering when adding context.
5. **Models and actions.** core/src/config.ts and config/discovery.ts merge settings. provider.ts, model-resolver.ts and plugin/provider/ select providers. ai/src supplies transports. core/src/tool/, mcp/, permission.ts and file-mutation.ts cover tool execution, permission decisions and edits. A provider connection alone does not prove tool support.
6. **Persistence.** core/src/database/ owns SQLite schema and migrations. session/store.ts, sql.ts and projector.ts persist and reconstruct sessions. The verified service database contained session_v2, session_message and session_part. The desktop's separate SQLite store handles local window state. Consume the API for features instead of writing either database directly.

## Change strategy

- Use settings, agents, skills and project instructions for behavior first. Add MCP tools or core plugins for reusable capabilities. Project plugins belong under .opencode/plugins. Global plugins use the private configuration directory.
- Use desktop/plugins and the Psychoscript contract for UI surfaces. Move native capabilities into separate desktop/features crates with narrow host interfaces and kernel slots. Keep shared session-view and opencode-ui independent of the application shell.
- Discuss durable multi-agent scheduling, changes to permissions, new network services, or schema changes before implementing them. Evaluate existing core automation, job and subagent facilities first. A later research workflow can begin with a read-only agent and explicit source tools.
- Keep packaging in cyberdeck/. Preserve internal OpenCode identifiers, compatibility names, attribution and provider trademarks. Some secondary strings, translations and About credits remain upstream. Review profile, updater and service paths at every upgrade. The app disables upstream auto-update to avoid replacing the local fork.

## Git workflow

Cyberdeck has independent history on the `cyberdeck` branch of `origin`. Its starting snapshot is based on OpenCode v2.6.4. This checkout keeps a read-only `upstream` remote for explicit use. Avoid fetching all upstream tags into the project.

For upgrades, compare the pinned release with the proposed release in a separate temporary checkout of [OpenCode](https://github.com/anomalyco/opencode). Apply reviewed changes on a Cyberdeck branch without merging unrelated histories. For the pre-push lint check, set `LINT_BASE=origin/cyberdeck` if upstream branches are present locally.

Review lockfiles, Rust and Bun pins, the CLI version in build.sh, theme defaults, credential paths and session migrations. Run the full build and manual verification on a separate macOS test account before opening a migrated profile. Preserve a backup of both stores while the service is stopped. If modifying public HttpApi definitions, regenerate clients from packages/client per AGENTS.md.

## Live awareness

The desktop’s `shell/activity` module projects existing session metadata, pending requests, execution events and job state into the sidebar, session header and Activity popover. Requests take precedence over work. The global count folds running descendants into their root session on the selected service. Project and standalone filters apply separately to navigation and search.

The event handler retains at most 128 in-flight actions per window. It pairs tool names with arguments by service, session and call ID, keeping a display label, tool category and up to 64 checkout-relative file targets per action. Execution boundaries and disconnects clear stale detail. A run already in progress can show “Working” until another event supplies detail. The existing one-time request reads on connection also cover running families with the sidebar hidden.

Terminal indicators require an explicit execution outcome. The service’s viewed time clears unread results. The popover shows the eight most recent root results in the last 24 hours from loaded session metadata. Activity adds no transcript fetches, periodic server queries, storage, model requests or protocol changes.

## Workspace awareness

The stream worker extracts patch headers and forwards compact path and line counts from existing tool metadata. The file tree and editor share the same checkout and path lookup, including pending edit permissions. A filename alone cannot match a file in another directory. Shell commands and external programs may write without declaring targets.

For an overlapping edit, the editor holds manual input in the window and blocks review writes to the file. A successful tool mutation checks matching open documents. Resuming autosave requires unchanged disk contents. Explicit reload replaces the buffer only after a successful read. This is optimistic conflict detection. It does not lock the filesystem or persist paused buffers on exit.

`shell/activity/runs.rs` retains up to 64 recent or in-progress root runs in a window. It counts successful tools and up to 64 distinct files with reported line changes, folding child work into the active parent. Only an observed success with a matching idle timestamp exposes a summary. Links open the current Git review at the first reported file. Commit attribution still uses its own evidence.

The macOS host routes the existing notification kinds through Rune. The opt-in `backgroundSessions` preference lives alongside the existing notification switches. While Cyberdeck is focused, only the foreground window can post these alerts, and its active session family is excluded. Event claims prevent duplicate alerts across windows. Native delivery still respects system permission, session muting and preview preferences.

## Desktop workspaces

The local desktop uses the selected checkout path as a workspace key before the first message. The shell resolves it in `shell/panels.rs`. Files, quick open, panels and terminals use the workspace key. Chat and model operations still require a real session. A new session can reuse the checkout’s panel strip, while existing session strips keep their own layouts. Persistent terminals use a stable path-derived group ID and an explicit working directory.

New task uses the server scratch API when enabled. On the bundled Mac service without that endpoint, the desktop creates the same UUID folder structure locally. The runtime recognizes those folders as individual scratch projects. Remote servers retain their own folder management.

The window header opens one navigator in the primary right pane. `apps/desktop/src/surfaces/files/explorer.rs` switches between the native workspace tree and local code search. It uses the measured panel width and the existing panel divider. A pinned navigator shares the pane with a document at 600 points or wider. Compact panes show one surface at a time. The checkout stores the pin preference, and the old left sidebar mode is ignored. The bundled file plugin renders the document inside this layout and keeps its separate mobile viewer.

The workbench owns the path, mode selector and file actions for local Mac documents. `apps/desktop/src/surfaces/files/workbench` holds the editor, file replacement and Git review logic. Editor state is keyed by directory and path. Autosave checks the previous bytes before replacing a regular file via a sibling temporary file. The editor retains basic Unix permissions and uniform CRLF line endings. Use an external editor for files that need extended attributes or ACLs preserved.

The built-in Review panel owns Files Changed. The desktop adds commit checkboxes and local undo controls to the unified and split views. The session filter builds a view of matching blocks with their original line numbers and surrounding context. The tree, navigation and line totals use that view. The full checkout diff stays available when the filter is cleared. A block is a run of additions and removals bounded by unchanged lines. The desktop compares the displayed Git blocks to an unstaged diff in a background job. Before writing, it rechecks the block, verifies that reversing the working changes reproduces the exact index text and compares the current disk bytes. Undo for tracked text leaves the index untouched. The visible workbench follows the review reader’s debounced filesystem updates and checks Git status periodically. Finishing a run updates the open review without switching tabs. Folder expansion and source offsets use the desktop preference store.

The local Git controls in `workbench/repo` use macOS Git in background jobs. The review reads completed tool patches through the existing session message API. Edit and write tools retain the resulting file diff after formatting. Editor saves store bounded per-file lists of line positions and content hashes under the session and checkout. Session-wide snapshots can include concurrent writers, so preselection requires evidence matching a current Git block. The desktop remembers the filter and checked block fingerprints in memory per session and checkout. Fingerprints use the path, file modes, HEAD line position and both sides of the edit. Switching sessions discards the old patch and commit actions. A fresh scan restores matching selections even if an earlier insertion shifted the working-tree line. Only checked blocks in the active scope go into the commit or message request. Changing the selected set invalidates an automatically generated subject.

The workbench lists new regular files as whole additions, using Git’s raw records and binary statistics plus a SHA-256 digest of the file on disk. It keeps at most 1 MiB of text per file and 8 MiB in total. Empty and binary files have a review entry even without a text patch. Image previews are keyed by digest. Code Mode binary writes and completed image and video jobs can supply creation digests through existing tool metadata or completion notices. Only matching contents qualify for session selection. Older sessions and shell writes may require manual selection.

Stage and Unstage update a locked copy of the real index independently of the commit checkboxes. A new file moves to macOS Trash only after confirmation. The workbench retains the returned Trash location for Restore and checks for a replacement file before restoring. Staged additions must match the result of Git’s clean filters before removal or commit.

Git reports a new text file as one insertion. For a file edited after creation, the picker starts with the current Git addition and reverses the session’s recorded changes in memory, newest first. It checks each replacement against the current lines before undoing it. Line hashes include line endings. The picker selects the file only when the reconstructed content matches the creation patch. Missing evidence and unrelated edits leave it unchecked. The editor retains up to 128 saves per file and session, with individual line hashes for changed spans of up to 128 lines per side.

The commit path rechecks HEAD and the chosen blocks. One temporary index contains the selected changes. A second starts from the real index and incorporates the selected blocks alongside non-overlapping staged work. Git runs the commit with its usual hooks. After checking the committed tree, Cyberdeck installs the prepared index under the Git lock. The push preview uses an explicit upstream or publish destination and a separate confirmation. Generation uses the existing stateless text route. No new public API or prompt admission changes are required.

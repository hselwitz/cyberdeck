# CodeMirror 6 integration plan

> Not going ahead. The workbench uses Rune's native code editor instead. See the [workbench walkthrough](../CYBERDECK.md#right-workbench).

Proposed for the local macOS workbench. The first milestone is an offline, disposable editor inside the real Cyberdeck window. The first release replaces the text field in **Edit**. Opening a file still starts in **Preview**.

## What a user gets

Open a local file with ⌘P, choose **Edit**, and start typing at the current reading position. CodeMirror provides syntax highlighting, line numbers, indentation, bracket matching and closing, folding, multiple selections, undo and redo, and in-file find and replace. The native toolbar, file tree, agent indicators, recovery controls and Git review stay in place.

If an agent starts editing the same file, the user can keep typing. Cyberdeck holds their text in the window. If disk contents changed, the user can copy their draft or explicitly discard it and reload. If the agent made no change, the user can resume saving after Cyberdeck checks the file.

Keep the existing [workbench eligibility rules](../packages/desktop/apps/desktop/src/surfaces/files/workbench.rs) and [file restrictions](../packages/desktop/apps/desktop/src/surfaces/files/workbench/disk.rs), including the 512 KiB UTF-8 limit. Keep the current viewers on remote, narrow and non-Mac surfaces. Defer project-wide intelligence, inline patch approval, automatic merging and crash-persistent drafts.

## 0. Move project files into the right workbench

Implemented with the existing editor. See the [workbench walkthrough](../CYBERDECK.md#right-workbench). Find in files uses ⌥⌘F to keep ⇧⌘F available for session search. The CodeMirror host starts in Phase 1.

**The left sidebar always shows conversations.** Remove the entire Sessions / Files / Search switcher and the replacement file and search views. Keep new session, session search, drafts, activity and project controls where they are. A file action must never open, close or replace the conversation sidebar.

**The right pane owns the document and its navigator.** Put a labeled Files control with the existing Changes and workbench controls in the right end of the window header. It remains reachable when the workbench is closed, before a first prompt, and with the left sidebar hidden. Inside the workbench, keep one tab strip and a slim path row with document actions. Anchor the navigator to the far right, so toggling it keeps the code gutter still. Avoid a permanent icon rail or a second file tree.

| Intent | Behavior |
| --- | --- |
| Browse without an open file | Files opens the workbench directly to the tree. No blank editor beside it. Closing the last document returns here. |
| Browse with an open file | Files toggles the navigator. Files and Find in files share its space. Changes reuses that space for the existing review list and shows the diff in the document area. Returning to a file restores the prior context. |
| Open from chat, ⌘P or a search result | Reveal the document on the right. Do not force the tree open. Highlight the path if visible. Jump to the requested line and keep the chat scroll position. |
| Skim several files | Single click reuses one temporary tab. Double click or Edit keeps it open. Reuse an existing tab for the same file. Never replace a held or conflicted draft. |
| Work in a compact pane | Show one full-width surface at a time. Choosing a file returns to code. Files or Back restores the folder, selection, search results and scroll. Escape dismisses temporary navigation and restores focus. |
| Work in a wide pane | Offer a pin to keep a resizable tree beside the editor. Start with a 200 px tree and at least 400 px of code as layout hypotheses. Use the actual pane width. Honor a pin again when space returns. Never shrink chat to fit the tree. |
| An agent edits the open file | Show the agent and paused save status at the document, with a matching tree marker when visible. Keep the current tab and focus. Put recovery actions beside the affected draft. |

### Wiring and migration

- Remove the explorer hooks and dependency stamp in [sidebar.rs](../packages/desktop/apps/desktop/src/shell/view/sidebar.rs). Simplify [graphite.rs](../packages/desktop/apps/desktop/src/shell/view/graphite.rs) to session tools on the left. Move Open file, Refresh and Find in files to right-side controls. Keep session search distinct.
- Reuse [explorer.rs](../packages/desktop/apps/desktop/src/surfaces/files/explorer.rs) for search and the existing workspace tree data. Replace its Sessions mode and left-sidebar focus routing. Stop restoring `cyberdeck.explorer.projects` as a left navigation mode. Preserve folder expansion and reading positions. Remember explicit pinning per checkout.
- Use the existing [panel sidebar](../packages/desktop/apps/desktop/src/plugin_host/native/sidebar.rs) sizing and single-pane behavior. Remove the left-tree visibility branch in [files/mod.rs](../packages/desktop/apps/desktop/src/surfaces/files/mod.rs). Route the Preview folder button, quick open, chat references, draft actions and review links to the same right pane. Keep tree refresh and agent indicators working while Edit is active.
- Verify local, standalone and remote browsing, horizontal tabs, hidden sidebars, both dividers, narrow layouts, keyboard return focus, duplicate filenames and project switching. Check a saved project that previously opened in Files. Update the navigation walkthrough and screenshots when behavior ships.

**Exit condition.** From a blank project, browse, search, open a match, switch conversations, inspect a diff and return to the same line without ever displacing sessions or showing two file trees.

## 1. Prove the host before enabling writes

- Put a small TypeScript entry point and pinned CodeMirror dependencies in a private Bun workspace under `packages/`. Bundle locally with Bun. Have [build.sh](build.sh) put the assets in the app resources before signing, including on desktop-only rebuilds. Package license notices. Keep ordinary Cargo builds usable without the bundle.
- Use a development-only opt-in for the prototype. Attach a macOS WebKit child view to Rune's `NativeView` in the Edit area. Try [Wry](https://docs.rs/wry/latest/wry/struct.WebViewBuilder.html) first. The [scanner](../packages/desktop/apps/desktop/src/workspace/servers/connect_screen/view.rs) illustrates the Rune slot. Verify the child view actually attaches, resizes and accepts focus before committing to the adapter.
- Load only packaged assets, block external navigation, and pass source text as data. No CDN, local HTTP server, downloaded browser engine, or workspace filesystem API in JavaScript. Keep the host macOS-specific. Create it on first use, with one visible editor per window and separate document states.
- Start with disposable text and a visible **Scratch** label. Measure first focus, rapid tab switches, typing near 512 KiB and memory with one and ten documents. Include WebKit processes. Compare with the current editor on the same Mac and files.
- Verify ⌘P, ⌘F, ⌘Z, ⇧⌘Z, clipboard, IME composition, VoiceOver, drag selection, resizing, menus, modal overlays and focus return to chat. Check both light and dark themes. If Wry blocks native focus or lifecycle handling, try direct WKWebView hosting before changing editor libraries.

**Exit condition.** An offline launch can open, type, switch and return without lost input, duplicate shortcuts, clipped overlays or a WebView per tab. Record measurements and any regressions before starting the save integration.

## 2. Connect one real file end to end

Keep the adapter beside [workbench/panel.rs](../packages/desktop/apps/desktop/src/surfaces/files/workbench/panel.rs). Store host state in the existing workbench slot. Keep the public server API unchanged.

| Owner | Responsibilities |
| --- | --- |
| CodeMirror | Interactive text, selections, undo history, search, folding and scroll for each open document |
| Rust workbench | Document identity by checkout and path, latest received draft, last saved bytes, save state, session attribution and recovery |
| Native host | View lifecycle, focus, theme and ordered messages between the two |

Separate the current `Edit.input` widget from the draft used by `edited()`, **Copy my text**, resume and reload. Route both editors through one save path. Retain `File::replace`, expected-byte comparison, permissions, line endings, `repo::record` and review refresh. The current 350 ms timer refreshes the viewer after edits. It is not an autosave delay.

### Message contract

1. Rust opens a document with an opaque binding ID, starting revision, normalized text, language, appearance and position. Map the binding to the checkout, path and originating session in Rust. A fresh binding distinguishes a reload or reopen from the previous editor. Never take a write path from JavaScript.
2. CodeMirror sends one ordered change set per document-changing update, including undo and redo. Include the binding ID and base revision. Opening, restoring, theming and moving the cursor must never generate saves. Use full text for initial load and explicit resynchronization.
3. Apply ranges against the same pre-change document. [CodeMirror offsets](https://codemirror.net/docs/guide/) count UTF-16 units. Convert to Rust byte boundaries before applying edits, including simultaneous cursor edits and emoji. Set an explicit LF separator in CodeMirror, preserve literal carriage returns in mixed files, and restore uniform CRLF in Rust. Check the byte limit after conversion.
4. Advance the draft revision even while saving is paused. Distinguish receipt of a draft from a successful disk write. Report **Autosaved** only for a confirmed write or unchanged content at the latest revision. Ignore obsolete bindings. On a gap in the active binding, hold writes and request its current draft before resuming.
5. Preserve per-change autosave. Use the originating session for review evidence, even if the user has just selected another session. Recheck the existing local workspace and agent conditions before writing. If the original workspace is no longer active, retain the pending draft without writing into the new context.

**Exit condition.** Editing, undoing and redoing a disposable local file produce the expected disk bytes and session review evidence. Changing themes, selecting text or entering Edit without typing produces no write.

## 3. Preserve drafts during navigation and agent work

Use an explicit host lifecycle with a single transition function returning effects. Start in `Dormant`, move through `Loading` to `Attached`, and enter `Draining` on detach. On failure enter `Fallback`. Keep this separate from the existing `Ready`, `Held` and `Conflict` save states. A ready WebView can still contain a conflicted file.

| Event | Required behavior |
| --- | --- |
| Switch tab, Preview, session or workspace | Let navigation render immediately. Drain the old binding through its final revision before retiring it. Retain document state by checkout and path. A delayed edit must never target the new file or session. |
| Close tab or quit | Request the final revision before dropping the view. Keep paused documents on tab close as today. If the final draft cannot be confirmed, offer recovery or cancellation before teardown. Keep paused drafts explicitly window-local. |
| Agent targets this file | Keep accepting input. A local change during overlap enters Held. Block writes while the overlap lasts. Keep the existing agent banner and review protections. |
| Agent finishes or an external writer changes disk | Recheck expected bytes, including hidden documents. Allow manual resume from Held only when unchanged. On mismatch enter Conflict and preserve the draft. |
| Discard and reload | Replace the draft and reset history only after a successful read. Retire the old binding so late messages cannot undo the reload. |
| Missing bundle or host failure | Fall back to Rune before editing starts. After edits begin, recover from the last Rust draft and preserve paused state. If WebKit dies before delivering an edit, disclose that the newest input may be missing. Never silently reload from disk. |

Adapt `closed()`, `navigate()`, `agent_changed()` and `load_editor()` together. The current close path can immediately drop an unpaused document. An asynchronous host needs the final revision first. Release closed clean editor states, bound retained history and measure memory again. Never evict the sole copy of unsaved text.

**Exit condition.** Type and immediately switch, close or quit. Verify the last character and its session attribution. Repeat with two checkouts containing the same relative path, a hidden tab, an active agent, a denied edit permission, a failed reload and an external disk change.

## 4. Finish the editing experience and roll out

- Start with TypeScript/TSX, JavaScript/JSX, Rust, Python, JSON, Markdown, HTML and CSS. Use plain text for unknown formats. Configure CodeMirror extensions explicitly so editor shortcuts coexist with global Cyberdeck shortcuts.
- Match native font, line height, selection, gutter and theme colors. Reconfigure the theme without clearing history. Restore the reading position across Preview and Edit, giving an explicit search jump priority. Let CodeMirror handle its own scrolling.
- Manually verify empty files, final newlines, tabs, Unicode, uniform CRLF, mixed endings, long lines, multi-cursor edits, size-limit crossings, links, Git metadata, read-only files and executable permissions. Confirm native Preview, Git review, standalone tasks and existing fallback behavior still work.
- Build and run the packaged app against a disposable checkout. Follow the [desktop verification rules](../packages/desktop/AGENTS.md) and existing [Cyberdeck walkthrough](../CYBERDECK.md). Compare first-focus time, tab responsiveness and memory against phase 1. Keep the opt-in until save behavior matches the current workbench and any visible regressions have been resolved. Retain the Rune fallback for rollback.

## Follow-up work

1. **Send selection to chat.** Pass the selected text and file range to the composer for review. Keep submission under user control.
2. **Compare a paused draft with disk.** Show the draft alongside the current disk text in CodeMirror's merge view. Start with inspection. Define exactly what accepting a change writes and how Git review attributes it before enabling patch actions.
3. **Language intelligence.** Pilot one language using [CodeMirror's LSP client](https://codemirror.net/docs/ref/#lsp-client). Plan server discovery, workspace lifetime, unsaved document updates and diagnostics separately. The [current backend](../packages/core/src/file-mutation.ts) still identifies the LSP runtime as future work.

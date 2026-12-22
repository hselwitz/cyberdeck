# Design follow-ups

What the Cyberdeck design pass left undone, as of December 2026. The direction stays "instrument, not costume": no glow, CRT effects, glitch, display fonts, decorative hex, bracketed labels, animated backgrounds or persistent blur, and prose stays readable. The mockups live in the design artifact's canvas; the Changes artboard is titled "Proposed · Changes: review and commit".

## Git and changes

The Changes artboard is mostly built. What shipped: every change shown by default, an always-visible commit bar, one header band for tabs, branch and sync, files grouped under This session and Other changes, J / K / X from a file row, and a Review link on a turn's Changed files card. The rest:

1. **One long diff of all files.** The artboard stacks every changed file in one scrolling diff, with new files folded to a line such as "New file · 122 lines · Show". The review plugin ([panel.js](../packages/desktop/plugins/review/panel.js)) shows one file at a time on purpose, to match upstream's SessionReviewV2. This needs a rework of that plugin. Keep the one-file view as a toggle. It is the largest remaining win for reviewing an agent's work across files, and the riskiest.
2. **Merge the review band into the native band.** The plugin's 36 pt band (source picker, totals, Open in, line folding, Unified / Split) still sits under the native Changes / History band. Its state lives in the plugin's store (`Store.Value("diff")`, `Store.Value("panel")`, the document's source). Moving the controls into [repo/view.rs](../packages/desktop/apps/desktop/src/surfaces/files/workbench/repo/view.rs) needs a plugin-host bridge for those values. Then drop the plugin band in the workbench. With the file list open, the band's main side now holds only the right-hand controls.
3. **Correct the artboard's hint.** The list now shows J / K and X under it. The artboard still says Space, but a focused row uses Space to open itself. The keys work only while a file-list row has focus ([keys.rs](../packages/desktop/apps/desktop/src/plugin_host/native/diff/keys.rs)). Anywhere else, a letter still starts a prompt.
4. **Discard from a row menu.** Pass one took the trash button out of the file list. Discard now lives only in the diff's file header. The artboard puts it in a row's menu.
5. **Review from the activity line.** The collapsed "Edited LibraryView.tsx" line in a turn isn't pressable. Review lives on the Changed files card ([turn_diff.rs](../packages/desktop/crates/session-view/src/turn_diff.rs)), which needs Settings › Timeline › Changed files. That setting now defaults to on, but saved settings keep their old value.
6. **Shorter error keys.** The Git panel's messages moved into en.json under generated names such as `ui.git.error.modelUnavailableReviewThe`. Rename them to short, intent-based keys when next touching those files.

7. **What the sandbox shows** (see Testing notes). In the file tree, modified files (README.md, theme.css) show no M letter and no line counts, while added and deleted files show A and D. A file with one block staged in Git and one not looks like any other modified file.

8. **The narrow counter.** With the file list closed, the review band counts the files read so far (3/8), while the tab counts every changed file (9). They differ while a new folder is unopened.

The grouped list appears only when the panel shows every change, the session touched at least one file, and the window isn't narrow. The narrow Changes view is unchanged.

## Elsewhere

- **Tasks.** Every task makes a folder, even one that never writes a file, and nothing cleans them up. The sidebar has no list of tasks while a project is open.
- **Home.** With several servers connected, Projects falls back to the older grouped list, and Tasks shows only the current server. Neither has been tried live.
- **Piped commands.** A permission for `curl … | jq …` arrives as separate resources, so the card and Activity show two lines with no pipe between them. The request itself would have to carry the original command.

- **Graphite light theme.** It hasn't had a full pass since the dark-mode work. Check its panels, the commit bar and the transcript cards against the Cyberdeck theme.
- **Clippy and warnings.** Deferred. Builds print old warnings: unused `SlashRun` in plugin_host/mod.rs, a private `RunOutcome` in timeline-extras, and the unused `emit_line_vkey`, `is_pinned_top` and `bind_top_anchor`. Fold these into that cleanup.

## Testing notes

The desktop app has no automated tests for these surfaces, by policy ([packages/desktop/AGENTS.md](../packages/desktop/AGENTS.md)).

**Git sandbox.** [git-sandbox.sh](git-sandbox.sh) rebuilds a throwaway repository in a known state: two blocks in one file, one block staged in Git, a deleted file, an empty new file, a 402-line new file, a binary change, a long path, and two commits of history. A `--fixture` can't stand in for it, because the Git panel runs only against a real checkout and the app's own server (`workbench::local` requires a live session). Loosening that safety gate across the workbench for a fixture isn't worth it. Run it, then open the folder:

    cyberdeck/git-sandbox.sh                 # default: $TMPDIR/cyberdeck-git-sandbox
    Cyberdeck --live --directory "$TMPDIR/cyberdeck-git-sandbox"

Each run wipes and rebuilds the folder. It refuses `/`, your home folder, and any existing folder that isn't a sandbox. All changes start under Other changes. For the This session group, start a session in the sandbox and send "Follow the instructions in .sandbox/session-edits.md". That edits two files and adds one, which then list as this session's.

**Offscreen renders.** Verify by building, installing and driving the real app. The offscreen renderer (`Cyberdeck --live --at 8 --color-theme cyberdeck --scheme dark --script s.json --snap out.png`) renders either scheme without changing the user's theme. A script can tap elements by key, for example a `nav-row-<session id>` row, `deck-changes` (the title bar's Changes) and `turn-diff-review`. Background clicks can't switch sessions or send key presses, so keyboard checks need full-screen control.

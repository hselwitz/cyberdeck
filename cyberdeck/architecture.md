# Architecture and upstream maintenance

Cyberdeck 0.1 keeps the v2.6.4 process boundary. The native Rust/Rune window talks to the bundled OpenCode service. No new orchestrator, database, provider adapter or protocol was introduced. Paths below start in packages/.

## From prompt to edit

1. **Desktop.** desktop/apps/desktop/src/main.rs establishes per-user paths before Rune starts. The shell/view draft and splash share a wordmark. The dark palette is a selectable entry in apps/desktop/assets/themes.json. The settings feature persists appearance choices. The original theme and other themes remain selectable. Graphite adds workspace controls and session status in shell/view/graphite.rs. See the [Rune wiring guide](../packages/desktop/ARCHITECTURE.md).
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

The local cyberdeck branch descends from the release tag. The partial clone includes full commit history and fetches older file blobs on demand. The official remote is upstream, with pushing disabled. No origin is configured or published. Add an independent private origin only when one is chosen.

For a new stable tag, start with a clean checkout and run the following, replacing the example tag variable with the reviewed release.

```sh
git fetch upstream --tags
git switch cyberdeck
git switch -c upgrade-review
git merge --no-commit --no-ff "$reviewed_tag"
```

Review lockfiles, Rust and Bun pins, the CLI version in build.sh, theme defaults, credential paths and session migrations. Run the full build and manual verification on a separate macOS test account before opening a migrated profile. Preserve a backup of both stores while the service is stopped. Commit the reviewed merge and fast-forward cyberdeck. If modifying public HttpApi definitions, regenerate clients from packages/client per AGENTS.md.

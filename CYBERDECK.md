# Cyberdeck 0.2 · Graphite

Native Apple Silicon development build, based on [OpenCode v2.6.4](https://github.com/anomalyco/opencode/releases/tag/v2.6.4) at `a448ad5c1c124f63b3395a2099a9f19269282247`. Start with this guide. The upstream README describes OpenCode releases. See [architecture and extension points](cyberdeck/architecture.md).

## Graphite workspace

The sidebar lists recent sessions. Use the sidebar toggle for focus or switch back to tabs in Settings → Preferences. A new session shows the current folder, Git branch when available, and configured provider. The project shortcuts appear when there is room. In an active session use Open file or Terminal in the sidebar. The top-right panel toggle opens the inspector. Choose Review for real changes, context for usage, or a tool row to expand its details.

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

For a compatible service, replace the illustrative URL and model ID below. Omit apiKey for an unauthenticated endpoint. The same adapter accepts a local inference server's base URL. No local inference is configured here. See [upstream provider recipes](services/site/src/docs/content/providers.mdx).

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
echo "$demo"
```

Select a tool-capable model and Build. Ask it to read double.mjs and edit only that file so double returns twice its input, without shell commands. Inspect the tool results and edited source before running it.

```sh
(cd "$demo" && node --input-type=module -e '
import {double} from "./double.mjs"
import assert from "node:assert/strict"
for (const n of [0,-3,7,1.5]) assert.equal(double(n), 2*n)')
```

Quit and relaunch. Check that the session and tool results return. On this Mac the installed app completed both read and edit with GPT-5 Mini through OpenRouter, passed the four checks, restored the session and opened the Cyberdeck branch. Other providers and platforms were not exercised.

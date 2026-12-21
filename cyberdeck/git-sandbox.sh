#!/usr/bin/env bash
# Builds a throwaway Git repository in a known state, for looking at Cyberdeck's Git panel.
#
#   cyberdeck/git-sandbox.sh [folder]     # default: $TMPDIR/cyberdeck-git-sandbox
#
# It wipes and rebuilds the folder each run, so the panel always opens on the same changes.
# The Git panel needs a real checkout and the app's own server, so this is a folder to open in
# Cyberdeck, not a --fixture. See cyberdeck/design-followups.md.
set -euo pipefail

dir="${1:-${TMPDIR:-/tmp}/cyberdeck-git-sandbox}"
dir="${dir%/}"
case "$dir" in
  "" | "/" | "$HOME") echo "git-sandbox: refusing to use $dir" >&2; exit 1 ;;
esac
if [ -e "$dir" ] && [ ! -e "$dir/.sandbox" ]; then
  echo "git-sandbox: $dir exists and isn't a sandbox; pick another folder" >&2
  exit 1
fi
rm -rf "$dir"
mkdir -p "$dir"
cd "$dir"

git init -q -b main
git config user.name "Cyberdeck Sandbox"
git config user.email "sandbox@example.invalid"
git config commit.gpgsign false

mkdir -p .sandbox src/net src/ui docs assets "src/features/settings/panels/notifications/delivery"
echo "This folder is a Cyberdeck Git sandbox. Rebuild it with cyberdeck/git-sandbox.sh." > .sandbox/README
echo ".sandbox/" > .gitignore

cat > README.md <<'EOF'
# Lumen

A small client that keeps one event stream open.

## Setup

Run `npm install`, then `npm run dev`.

## Layout

- src/net: the stream client and its backoff
- src/ui: theme and components

## License

MIT
EOF

cat > src/net/stream.ts <<'EOF'
import type { EventStream } from "./types"
import { Backoff } from "./backoff"

export interface StreamOptions {
  url: string
  backoff?: Backoff
}

export function watchdog(stream: EventStream, reconnect: () => void) {
  stream.on("error", () => {
    reconnect()
  })
}
EOF

cat > src/net/backoff.ts <<'EOF'
export class Backoff {
  private attempt = 0

  next(): number {
    this.attempt += 1
    return Math.min(1000 * this.attempt, 10_000)
  }

  reset() {
    this.attempt = 0
  }
}
EOF

cat > src/ui/theme.css <<'EOF'
:root {
  --accent: #2f9e8f;
  --surface: #11181c;
  --text: #e3e9ee;
}

.panel {
  padding: 12px;
  border: 1px solid var(--surface);
}

.panel-title {
  font-weight: 600;
}
EOF

cat > docs/old-notes.md <<'EOF'
# Old notes

These notes describe the polling client we replaced.
EOF

printf '\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89' > assets/logo.png

git add -A
GIT_COMMITTER_DATE="2026-12-01T10:00:00" git commit -q --date "2026-12-01T10:00:00" -m "chore: start the sandbox"

echo "- docs: notes on the old polling client" >> README.md
git add README.md
GIT_COMMITTER_DATE="2026-12-02T10:00:00" git commit -q --date "2026-12-02T10:00:00" -m "docs: point the README at the old notes"

# Working changes that no session made: they list under Other changes.

# Two separate blocks in one file, to pick one and leave the other.
sed -i '' 's/Run `npm install`, then `npm run dev`./Run `npm install`, then `npm run dev` and open http:\/\/localhost:5173./' README.md
sed -i '' 's/^MIT$/MIT, see LICENSE./' README.md

# One block staged in Git, one not.
sed -i '' 's/--accent: #2f9e8f;/--accent: #67dfce;/' src/ui/theme.css
git add src/ui/theme.css
sed -i '' 's/font-weight: 600;/font-weight: 600;\n  letter-spacing: 0.02em;/' src/ui/theme.css

git rm -q docs/old-notes.md
: > src/ui/empty.ts
{
  echo "["
  for i in $(seq 1 399); do echo "  { \"id\": $i, \"name\": \"Recipe $i\", \"minutes\": $((i % 60 + 5)) },"; done
  echo "  { \"id\": 400, \"name\": \"Recipe 400\", \"minutes\": 45 }"
  echo "]"
} > src/ui/recipes.json
printf '\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x06\x00\x00\x00\x72\xb6\x0d\x24' > assets/logo.png
cat > src/features/settings/panels/notifications/delivery/QuietHoursScheduleEditor.tsx <<'EOF'
export function QuietHoursScheduleEditor() {
  return null
}
EOF

# The session's edits, kept out of the checkout until a session applies them (see the prompt below).
cat > .sandbox/session-edits.md <<'EOF'
Make exactly these three edits with your file edit tools, then stop. Don't run commands.

1. In src/net/stream.ts, replace the body of `watchdog` with:

   let timer = setTimeout(reconnect, 25_000)
   stream.on("message", () => {
     clearTimeout(timer)
     timer = setTimeout(reconnect, 25_000)
   })

2. In src/net/backoff.ts, change `Math.min(1000 * this.attempt, 10_000)` to
   `Math.min(1000 * 2 ** this.attempt, 30_000)`.

3. Create src/net/backoff.test.ts containing:

   import { expect, test } from "bun:test"
   import { Backoff } from "./backoff"

   test("backoff doubles and caps", () => {
     const b = new Backoff()
     expect(b.next()).toBe(2000)
     expect(b.next()).toBe(4000)
   })
EOF

cat <<EOF
Git sandbox ready: $dir

Without a session it shows these as Other changes:
  README.md                two blocks
  src/ui/theme.css         one block staged in Git, one not
  docs/old-notes.md        deleted
  src/ui/empty.ts          new, empty
  src/ui/recipes.json      new, 402 lines
  assets/logo.png          binary
  .../delivery/QuietHoursScheduleEditor.tsx   new, long path
History has two commits.

For the This session group, open the folder in Cyberdeck, start a session there and send:
  Follow the instructions in .sandbox/session-edits.md
EOF

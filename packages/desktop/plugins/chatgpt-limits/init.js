const plugin = require("@opencode/plugin");
const ui = require("@opencode/ui");

const MAC_CLI = "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";
const WEEK = 7 * 24 * 60;
const FIVE_HOURS = 5 * 60;
const REFRESH_MS = 5 * 60 * 1000;

function windows(result, now) {
    // Ignore model-specific buckets and custom gateway quotas.
    const limits = result?.rateLimitsByLimitId?.codex ?? result?.rateLimits;
    if (!limits || (limits.limitId && limits.limitId !== "codex")) return [];
    const rows = [];
    for (const window of [limits.primary, limits.secondary]) {
        if (!window || !Number.isFinite(window.usedPercent)) continue;
        const minutes = window.windowDurationMins;
        if (minutes !== WEEK && minutes !== FIVE_HOURS) continue;
        const reset = window.resetsAt * 1000;
        if (reset && reset <= now) continue;
        const weekly = minutes === WEEK;
        rows.push({
            name: weekly ? "Weekly" : "5 hours",
            minutes,
            color: weekly ? "text-interactive" : "status-info",
            used: Math.max(0, Math.min(100, Math.round(window.usedPercent))),
            reset,
        });
    }
    // Codex reports weekly as primary on plans without a five-hour window.
    return rows.sort((a, b) => b.minutes - a.minutes);
}

async function readLimits(Process, program, version) {
    const clientInfo = { name: "cyberdeck", version };
    const child = Process.Spawn({
        program,
        args: ["app-server"],
        stdin: JSON.stringify({ id: 1, method: "initialize", params: { clientInfo } }) + "\n",
        keepStdin: true,
        timeout: 15,
    });
    let pending = "";
    let result = null;
    child.Output.Connect((stream, chunk) => {
        if (stream !== "stdout") return;
        const lines = (pending + chunk).split("\n");
        pending = lines.pop();
        for (const line of lines) {
            if (!line.trim()) continue;
            let message;
            try {
                message = JSON.parse(line);
            } catch {
                child.Kill();
                return;
            }
            if (message.id === 1 && message.result) {
                child.Write('{"method":"initialized","params":{}}\n{"id":2,"method":"account/rateLimits/read","params":{}}\n');
            } else if (message.id === 2 || message.id === 1) {
                result = message.result;
                // EOF before the reply cancels the outstanding read.
                child.Write("", true);
            }
        }
    });
    const exit = await child.WaitAsync();
    return { result, missing: !!exit.error };
}

function rings(rows) {
    return ui.box({ key: "chatgpt-rings", w: 32, h: 32, shrink: false }, rows.map((row, index) => {
        const inset = index * 5;
        const size = 32 - 2 * inset;
        return ui.progressCircle({
            key: row.name,
            pin: { left: inset, top: inset },
            size,
            // The compact progress circle uses a 14-unit view box at every size.
            strokeWidth: 14 * 3 / size,
            track: "surface-4",
            progress: row.color,
            percentage: row.used,
        });
    }));
}

function figure(row) {
    return ui.row({ w: "full", align: "center", gap: 2 }, [
        ui.text(row.name, { size: 11, lineHeight: 15, color: "text-muted", grow: 1, minW: 0, truncate: true }),
        ui.text(row.used + "%", { size: 11.5, lineHeight: 15, tabular: true, weight: "medium", color: row.color }),
    ]);
}

module.exports = plugin.defineWindow((ctx) => {
    const { App } = ctx.services;
    if (App.Platform === "web") return;
    const { Process, System, Popover, I18n, Toast } = ctx.services;
    const changed = ctx.CreateSignal();
    let program = "codex";
    let rows = [];
    let reading = false;
    let timer = null;
    let focused = true;
    let lastRead = 0;

    function schedule() {
        if (timer) task.cancel(timer);
        timer = null;
        if (!focused || reading || !program) return;
        const now = System.Now();
        let due = lastRead + REFRESH_MS;
        for (const row of rows) {
            if (row.reset) due = Math.min(due, row.reset + 1000);
        }
        timer = task.delay(Math.max(0, due - now) / 1000, () => {
            timer = null;
            task.spawn(refresh);
        });
    }

    async function refresh(manual = false) {
        if (reading) return;
        reading = true;
        // A manual refresh also rediscovers Codex after an installation.
        if (!program) program = "codex";
        let reply = await readLimits(Process, program, App.Version);
        if (reply.missing && App.Platform === "macos" && program === "codex") {
            program = MAC_CLI;
            reply = await readLimits(Process, program, App.Version);
        }
        reading = false;
        lastRead = System.Now();
        const next = windows(reply.result, lastRead);
        if (!next.length && Popover.IsOpen("limits")) Popover.Close();
        if (!next.length && manual) {
            Toast.Info("ChatGPT limits unavailable", reply.missing
                ? "Install the Codex CLI to see your limits."
                : "Check your ChatGPT sign-in in Codex and try again.");
        }
        const visible = rows.length || next.length;
        rows = next;
        if (visible) changed.Fire();
        if (reply.missing) program = null;
        schedule();
    }

    ctx.FocusChanged.Connect((active) => {
        focused = active;
        schedule();
    });
    ctx.AddCommand({
        id: "refresh",
        title: "Refresh ChatGPT limits",
        run: () => task.spawn(() => refresh(true)),
    });
    ctx.AddSlot({
        id: "meter",
        at: "sidebar.footer",
        render: (view) => view.Memo("meter", changed.Version(), () => {
            if (!rows.length) return null;
            const summary = rows.map((row) => row.name + " " + row.used + "% used").join(", ");
            return ui.row({
                w: "full", px: 2, py: 6, gap: 6, align: "center",
                role: "button", label: "ChatGPT limits, " + summary, help: "View limits and reset times",
                helpSide: "top", radius: 6, hover: "surface-hover", press: "surface-press",
                onPress: () => {
                    if (!Popover.IsOpen("limits")) task.spawn(() => refresh(true));
                    Popover.Toggle({ id: "limits", anchorKey: "chatgpt-rings", side: "top", align: "start", gap: 20 });
                },
            }, [
                rings(rows),
                ui.col({ grow: 1, minW: 0, gap: 2 }, [
                    ui.text("ChatGPT usage", { size: 11, weight: "medium", tracking: -0.25, color: "text-chrome", noWrap: true }),
                    ...rows.map(figure),
                ]),
            ]);
        }),
    });
    ctx.AddPopover({
        id: "limits", title: "ChatGPT limits", width: 240,
        render: (view) => view.Memo("details", changed.Version(), () => ui.col({
            w: 240, pad: 12, gap: 10, radius: 8, fill: "surface-1", shadow: "floating",
        }, [
            ui.text("ChatGPT usage", { size: 13, weight: "medium", color: "text-chrome" }),
            ...rows.map((row) => ui.col({ w: "full", gap: 3 }, [
                figure(row),
                row.reset > 0 && ui.text("Resets " + I18n.Date(row.reset, "monthDayTime"), { size: 12, color: "text-muted" }),
            ])),
            ui.text("Local Codex · Updated " + I18n.Date(lastRead, "time"), { size: 11, color: "text-muted" }),
            ui.row({
                w: "full", role: "button", key: "manage", radius: 4, py: 4, hover: "surface-hover",
                onPress: () => {
                    Popover.Close();
                    System.OpenExternal("https://chatgpt.com/settings/usage");
                },
            }, [ui.text("Manage usage", { color: "text-interactive", size: 12 })]),
        ])),
    });
    task.spawn(refresh);
});

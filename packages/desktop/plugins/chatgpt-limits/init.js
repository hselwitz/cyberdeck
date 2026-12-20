const plugin = require("@opencode/plugin");
const ui = require("@opencode/ui");

const MAC_CLI = "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";
const WEEK = 7 * 24 * 60;
const FIVE_HOURS = 5 * 60;
const REFRESH_MS = 5 * 60 * 1000;

function codexWindows(result) {
    // Ignore model-specific buckets and custom gateway quotas.
    const limits = result?.rateLimitsByLimitId?.codex ?? result?.rateLimits;
    if (!limits || (limits.limitId && limits.limitId !== "codex")) return [];
    return [limits.primary, limits.secondary].filter(Boolean).map((window) => ({
        minutes: window.windowDurationMins,
        used: window.usedPercent,
        reset: window.resetsAt * 1000,
    }));
}

function windows(data, now) {
    const rows = [];
    for (const { minutes, used, reset } of data) {
        if (!Number.isFinite(used)) continue;
        if (minutes !== WEEK && minutes !== FIVE_HOURS) continue;
        if (reset && reset <= now) continue;
        const weekly = minutes === WEEK;
        const percentage = Math.max(0, Math.min(100, Math.round(used)));
        rows.push({
            name: weekly ? "Weekly" : "5 hours",
            minutes,
            value: percentage + "%",
            color: weekly ? "text-interactive" : "status-info",
            used: percentage,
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
    return ui.box({ key: "subscription-rings", w: 32, h: 32, shrink: false }, rows.map((row, index) => {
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

// GitHub prices each AI credit at one US cent.
function dollars(cents) {
    return "$" + (Math.round(cents) / 100).toFixed(2);
}

function figure(row) {
    return ui.row({ w: "full", align: "center", gap: 2 }, [
        ui.text(row.name, { size: 11, lineHeight: 15, color: "text-muted", grow: 1, minW: 0, truncate: true }),
        ui.text(row.value + " used", { size: 11.5, lineHeight: 15, tabular: true, weight: "medium", color: row.color }),
    ]);
}

module.exports = plugin.defineWindow((ctx) => {
    const { App } = ctx.services;
    if (App.Platform === "web") return;
    const { Composer, Process, Server, System, Popover, I18n } = ctx.services;
    const changed = ctx.CreateSignal();
    const connection = ctx.CreateSignal();
    let selected = null;
    let program = "codex";
    let rows = [];
    let reading = false;
    let timer = null;
    let focused = true;
    let lastRead = 0;

    function schedule() {
        if (timer) task.cancel(timer);
        timer = null;
        if (!selected || !focused || reading || !program) return;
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

    async function readSubscription(current) {
        if (current.name === "Copilot") {
            const res = await Server.RpcAsync("cyberdeck.copilot", "limits", {}, { directory: current.dir, timeout: 10 });
            if (!res.ok || !Array.isArray(res.json?.output)) return [];
            return res.json.output.map((budget) => {
                const used = Math.round(budget.used);
                if (budget.total > 0) {
                    const spent = budget.consumed ?? budget.total * budget.used / 100;
                    return {
                        name: "Monthly",
                        color: "text-interactive",
                        used,
                        value: (budget.consumed == null ? "≈" : "") + dollars(spent),
                        detail: dollars(budget.total - spent) + " left of " + dollars(budget.total) + " USD",
                        reset: budget.reset,
                    };
                }
                return {
                    name: budget.period,
                    color: budget.period === "Session" ? "status-info" : "text-interactive",
                    used,
                    value: used + "%",
                    reset: budget.reset,
                };
            });
        }
        if (current.name === "Claude") {
            const res = await Server.RpcAsync("cyberdeck.claude", "limits", {}, { directory: current.dir, timeout: 25 });
            return res.ok && Array.isArray(res.json?.output) ? res.json.output : [];
        }
        if (!program) program = "codex";
        const read = async () => {
            try {
                return await readLimits(Process, program, App.Version);
            } catch {
                return { missing: true };
            }
        };
        let reply = await read();
        if (selected !== current) return [];
        if (reply.missing && App.Platform === "macos" && program === "codex") {
            program = MAC_CLI;
            reply = await read();
        }
        if (reply.missing && selected === current) program = null;
        return codexWindows(reply.result);
    }

    async function refresh() {
        if (!selected || reading) return;
        const current = selected;
        reading = true;
        let data = [];
        try {
            data = await readSubscription(current);
        } catch {
            // Optional CLIs and older servers may not provide subscription data.
        }
        reading = false;
        if (selected !== current) return refresh();
        lastRead = System.Now();
        const next = current.name === "Copilot" ? data.filter(row => !row.reset || row.reset > lastRead) : windows(data, lastRead);
        if (!next.length && Popover.IsOpen("limits")) Popover.Close();
        const visible = rows.length || next.length;
        rows = next;
        if (visible) changed.Fire();
        schedule();
    }

    ctx.FocusChanged.Connect((active) => {
        focused = active;
        schedule();
    });
    Server.Connected.Connect(() => connection.Fire());
    Server.OnEvent("credential.").Connect(() => connection.Fire());
    Server.OnEvent("integration.updated").Connect(() => connection.Fire());

    function subscriptionSelected() {
        if (!Composer.Active()) return null;
        const provider = Composer.Model()?.providerId;
        const dir = Composer.Directory();
        if (provider === "github-copilot") return { name: "Copilot", dir, revision: connection.Version() };
        if (provider === "claude-agent") return { name: "Claude", dir };
        if (provider !== "openai") return null;
        const query = dir ? "?location%5Bdirectory%5D=" + Server.EncodeUri(dir) : "";
        const res = Server.Resource("/api/integration/openai" + query, connection.Version());
        // The server lists the active connection first, including API keys from the environment.
        const active = res.json?.data?.connections?.[0];
        return active?.method === "oauth" && !active.status ? { name: "ChatGPT", dir } : null;
    }

    ctx.AddCommand({
        id: "refresh",
        title: "Refresh subscription limits",
        enabled: () => !!selected,
        run: () => task.spawn(refresh),
    });
    ctx.AddSlot({
        id: "meter",
        at: "sidebar.footer",
        render: (view) => {
            const active = subscriptionSelected();
            if (selected?.name !== active?.name || selected?.dir !== active?.dir || selected?.revision !== active?.revision) {
                selected = active;
                program = "codex";
                rows = [];
                changed.Fire();
                task.defer(() => {
                    if (Popover.IsOpen("limits")) Popover.Close();
                    if (selected) return refresh();
                    schedule();
                });
            }
            if (!selected) return null;
            return view.Memo("meter", changed.Version(), () => {
                if (!rows.length) return null;
                const summary = rows.map((row) => row.name + " " + row.value + " used").join(", ");
                return ui.row({
                    w: "full", px: 2, py: 6, gap: 6, align: "center",
                    role: "button", label: selected.name + " limits, " + summary, help: "View limits and reset times",
                    helpSide: "top", radius: 6, hover: "surface-hover", press: "surface-press",
                    onPress: () => {
                        if (!Popover.IsOpen("limits")) task.spawn(refresh);
                        Popover.Toggle({ id: "limits", anchorKey: "subscription-rings", side: "top", align: "start", gap: 20 });
                    },
                }, [
                    rings(rows),
                    ui.col({ grow: 1, minW: 0, gap: 2 }, [
                        ui.text(selected?.name + " usage", { size: 11, weight: "medium", tracking: -0.25, color: "text-chrome", noWrap: true }),
                        ...rows.map(figure),
                    ]),
                ]);
            });
        },
    });
    ctx.AddPopover({
        id: "limits", title: "Subscription limits", width: 240,
        render: (view) => view.Memo("details", changed.Version(), () => ui.col({
            w: 240, pad: 12, gap: 10, radius: 8, fill: "surface-1", shadow: "floating",
        }, [
            ui.text(selected?.name + " usage", { size: 13, weight: "medium", color: "text-chrome" }),
            ...rows.map((row) => ui.col({ w: "full", gap: 3 }, [
                figure(row),
                row.detail && ui.text(row.detail, { size: 12, color: "text-muted" }),
                row.reset > 0 && ui.text("Resets " + I18n.Date(row.reset, "monthDayTime"), { size: 12, color: "text-muted" }),
            ])),
            ui.text((selected?.name === "Copilot" ? "GitHub Copilot" : selected?.name === "Claude" ? "Claude Code" : "Local Codex") + " · Updated " + I18n.Date(lastRead, "time"), { size: 11, color: "text-muted" }),
            ui.row({
                w: "full", role: "button", key: "manage", radius: 4, py: 4, hover: "surface-hover",
                onPress: () => {
                    Popover.Close();
                    System.OpenExternal(selected?.name === "Copilot" ? "https://github.com/settings/copilot" : selected?.name === "Claude" ? "https://claude.ai/settings/usage" : "https://chatgpt.com/settings/usage");
                },
            }, [ui.text("Manage usage", { color: "text-interactive", size: 12 })]),
        ])),
    });
});

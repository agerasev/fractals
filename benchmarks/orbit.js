// MessageChannel yields a browser task without the nested setTimeout clamp.
// Resolving a Promise immediately would only yield a microtask and starve UI.
const byId = id => document.getElementById(id);
const channel = new MessageChannel();
let continuation;
channel.port1.onmessage = () => { const resume = continuation; continuation = null; resume(); };
const yieldTask = () => new Promise(resolve => { continuation = resolve; channel.port2.postMessage(null); });
let cancelled = false;
let active = false;
let frameTimes = [];
let lastFrame;
function heartbeat(now) {
    if (active && lastFrame !== undefined) frameTimes.push(now - lastFrame);
    lastFrame = active ? now : undefined;
    byId("heartbeat").style.opacity = String(0.4 + 0.6 * (1 + Math.sin(now / 200)) / 2);
    requestAnimationFrame(heartbeat);
}
requestAnimationFrame(heartbeat);
byId("cancel").onclick = () => { cancelled = true; };

async function benchmark() {
    const { Run, case_count } = window.wasmBindings;
    const rows = [];
    cancelled = false;
    active = true;
    frameTimes = [];
    byId("run").disabled = true;
    byId("cancel").disabled = false;
    byId("results").replaceChildren();
    const deadline = performance.now() + 300_000;
    const calls = { setup: 0, advance: 0, report: 0, free: 0, yield: 0 };
    const visibility = [];
    const onVisibility = () => visibility.push({ time_ms: performance.now(), state: document.visibilityState });
    onVisibility();
    document.addEventListener("visibilitychange", onVisibility);
    const measure = (phase, fn) => {
        const started = performance.now();
        try { return fn(); }
        finally { calls[phase] = Math.max(calls[phase], performance.now() - started); }
    };
    const pause = async () => {
        const started = performance.now();
        await yieldTask();
        calls.yield = Math.max(calls.yield, performance.now() - started);
    };
    try {
        for (let id = 0; id < case_count(); ++id) {
            for (let repetition = 0; repetition < 4; ++repetition) {
                byId("status").textContent = `Case ${id + 1}/${case_count()}, ${repetition ? `run ${repetition}/3` : "warm-up"}`;
                const run = measure("setup", () => new Run(id, 2.0));
                try {
                    while (measure("advance", () => run.advance())) {
                        await pause();
                        if (cancelled) throw new Error("Cancelled");
                        if (performance.now() > deadline) throw new Error("Five-minute benchmark timeout");
                    }
                    if (repetition) rows.push(JSON.parse(measure("report", () => run.report())));
                } finally { measure("free", () => run.free()); }
                await pause();
            }
            const measured = rows.slice(-3).sort((a, b) => a.active_ms - b.active_ms);
            const row = measured[1];
            const tr = document.createElement("tr");
            for (const value of [row.scene, row.bits, row.iterations, row.active_ms.toFixed(2), row.wall_ms.toFixed(2), row.slice_p95_ms.toFixed(2), row.slice_max_ms.toFixed(2)]) {
                const td = document.createElement("td"); td.textContent = value; tr.append(td);
            }
            byId("results").append(tr);
        }
        byId("status").textContent = "Complete";
    } catch (error) {
        byId("status").textContent = String(error);
    } finally {
        active = false;
        document.removeEventListener("visibilitychange", onVisibility);
        frameTimes.sort((a, b) => a - b);
        const frames = { count: frameTimes.length, p95_ms: frameTimes[Math.floor(frameTimes.length * 0.95)] ?? null, max_ms: frameTimes.at(-1) ?? null };
        const result = { user_agent: navigator.userAgent, scheduler: "MessageChannel", status: byId("status").textContent, frames, max_call_ms: calls, visibility, rows };
        byId("raw").textContent = JSON.stringify(result, null, 2);
        byId("frames").textContent = `Animation callbacks: ${frames.count}; frame interval p95: ${frames.p95_ms?.toFixed(2)} ms; max: ${frames.max_ms?.toFixed(2)} ms. Includes warm-up, reporting, and scheduling; not a GPU frame rate. Longest Wasm call (including warm-up): ${Math.max(calls.setup, calls.advance, calls.report, calls.free).toFixed(2)} ms; longest task yield: ${calls.yield.toFixed(2)} ms.`;
        byId("run").disabled = false;
        byId("cancel").disabled = true;
        window.dispatchEvent(new CustomEvent("orbit-benchmark-complete", { detail: result }));
    }
}
byId("run").onclick = benchmark;
window.addEventListener("TrunkApplicationStarted", () => {
    byId("run").disabled = false;
    byId("status").textContent = "Ready";
    if (new URLSearchParams(location.search).has("autorun")) benchmark();
});

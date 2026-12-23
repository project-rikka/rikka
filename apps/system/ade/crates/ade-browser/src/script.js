(() => {
    const host = window.rikka.messageHandlers.adeBrowser;
    const ask = (op, args = {}) => host.postMessage({ op, args });
    let lines = [];
    const written = value => {
        if (typeof value === "string") return value;
        try {
            return JSON.stringify(value) ?? String(value);
        } catch {
            return String(value);
        }
    };
    for (const level of ["log", "info", "warn", "error"]) {
        console[level] = (...values) => { lines.push(values.map(written).join(" ")); };
    }
    globalThis.state = {};
    globalThis.cdp = (method, params = {}, session = null) => ask("cdp", { method, params, session });
    globalThis.cdp.next = (method, seconds = 30) => ask("next", { method, seconds });
    globalThis.page = (work, ...given) => ask("page", {
        source: typeof work === "function"
            ? `(${work})(...${JSON.stringify(given)})`
            : String(work),
    });
    globalThis.goto = (url, newTab = false) => ask("open", { url, new_tab: newTab });
    globalThis.look = (show = "elements", more = {}) => ask("look", { show, ...more });
    globalThis.act = (...steps) => ask("act", { steps: steps.flat() });
    globalThis.tabs = () => ask("tabs");
    globalThis.selectTab = tab => ask("select", { tab });
    globalThis.sleep = seconds => new Promise(done => setTimeout(done, seconds * 1000));
    globalThis.__run = async work => {
        lines = [];
        try {
            const value = await work();
            return { value: value === undefined ? null : JSON.parse(JSON.stringify(value) ?? "null"), lines };
        } catch (error) {
            return { failed: String(error?.stack ?? error), lines };
        }
    };
})();

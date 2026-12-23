# Scripts of `{{run_tool}}`

Every helper returns a promise; `await` it. A helper that fails throws.

| Helper | Does |
|---|---|
| `page(fn, ...args)` | Runs `fn` in the active tab's own page and gives back its JSON result. `args` must be JSON; `fn` sees nothing of the script's variables. |
| `cdp(method, params, session)` | Sends a DevTools command to the active tab, or to a frame's `session`. |
| `cdp.next(method, seconds)` | The next event of that name as `{ session, params }`. Call it before what causes the event, await it after. |
| `goto(url, newTab)` | Opens a page, waits for it and gives its elements as text. |
| `act({ op: "click", target: "e4" }, …)` | The steps of `{{act_tool}}`. |
| `look("elements", { within })`, `look("text", { from })` | Text, as `{{look_tool}}` gives it. |
| `look("picture", { region })` | Adds the picture to the reply. |
| `tabs()`, `selectTab(n)`, `sleep(seconds)` | |

`state` is one object that lives across runs. Print little: filter and count in the script, not in the reply.

## Patterns

Read a list or table in one go:

```js
return await page(() => [...document.querySelectorAll("table tr")].map(row => [...row.cells].map(cell => cell.innerText.trim())));
```

Go through many pages and keep what was found:

```js
state.items ??= [];
for (const url of ["https://example.com/a", "https://example.com/b"]) {
    await goto(url);
    state.items.push(await page(() => ({ title: document.title, price: document.querySelector(".price")?.innerText })));
}
return state.items;
```

Read what a page loads instead of what it draws:

```js
await cdp("Network.enable");
const heard = cdp.next("Network.responseReceived", 20);
await act({ op: "click", target: "e7" });
const { params } = await heard;
return (await cdp("Network.getResponseBody", { requestId: params.requestId })).body;
```

Use the site's own session for its API: `page(async () => (await fetch("/api/orders")).json())`.

Load everything of an endless list: scroll with `page(() => scrollTo(0, document.body.scrollHeight))` and `sleep(1)` until the count stops growing.

A frame of another site has a DevTools session of its own: `cdp("Target.getTargets")` names it, and `cdp.next("Target.attachedToTarget")` gives its session when it arrives. The steps and elements reach into frames by themselves.

Sites notice `Runtime.enable`; `page` and the other helpers do without it.

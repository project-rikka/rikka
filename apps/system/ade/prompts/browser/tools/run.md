+++
name = "Run"

[params]
script = "The body of an async function. `return` or `console.log` what you need, and no more."
seconds = "Longest run: 60 by default, at most 600."
tab = "Tab the script starts on; the active tab when omitted."
+++

Runs JavaScript that drives the browser, on a page of its own beside the sites. It has `page(fn, ...args)` to run a function in the site's page, `cdp(method, params)` for every DevTools command, and `goto`, `act`, `look`, `tabs`, `selectTab`, `sleep`. Values kept on `state` are there in the next run; there are no files or Node modules. The `script` guide has the details.

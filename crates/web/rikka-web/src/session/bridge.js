(() => {
  const post = globalThis.BINDING;
  if (!post) return;
  delete globalThis.BINDING;
  const waiting = new Map();
  let last = 0;
  const send = (name, replies, body = null) => {
    const id = replies ? ++last : 0;
    const settled = replies ? new Promise((resolve, reject) => waiting.set(id, { resolve, reject })) : undefined;
    post(JSON.stringify({ name, id, body, url: location.href, top: window === window.top }));
    return settled;
  };
  const messageHandlers = Object.fromEntries(
    HANDLERS.map(([name, replies]) => [name, { postMessage: (body) => send(name, replies, body) }]),
  );
  const settle = (id, value, failure) => {
    const { resolve, reject } = waiting.get(id) ?? {};
    waiting.delete(id);
    if (failure === undefined) resolve?.(value);
    else reject?.(new Error(failure));
  };
  Object.defineProperty(globalThis, "rikka", { value: Object.freeze({ messageHandlers, settle }), configurable: true });
})();

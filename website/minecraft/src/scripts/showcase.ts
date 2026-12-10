const CLICK_WINDOW_MS = 1000;
const MINUTE_MS = 60_000;
const KEYS = new Set(["KeyW", "KeyA", "KeyS", "KeyD", "Space"]);
const SHARED_CHOICES = ["data-hud-template", "data-hud-accent"] as const;

function shareHudChoices(): void {
  document.addEventListener("change", (event) => {
    const chosen = event.target;
    if (!(chosen instanceof HTMLInputElement) || !chosen.checked) {
      return;
    }
    const marker = SHARED_CHOICES.find((name) => chosen.hasAttribute(name));
    if (marker === undefined) {
      return;
    }
    for (const twin of document.querySelectorAll<HTMLInputElement>(
      `input[${marker}][value="${CSS.escape(chosen.value)}"]`,
    )) {
      twin.checked = true;
    }
  });
}

function setText(holder: Element | null, text: string): void {
  const target = holder?.querySelector("[data-hud-text]");
  if (target && target.textContent !== text) {
    target.textContent = text;
  }
}

function tickClock(stage: HTMLElement): void {
  const clock = stage.querySelector("[data-clock]");
  const format = new Intl.DateTimeFormat(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
  const show = () => {
    setText(clock, format.format(new Date()));
    setTimeout(show, MINUTE_MS - (Date.now() % MINUTE_MS));
  };
  show();
}

function pressKeys(stage: HTMLElement): void {
  const cps = stage.querySelector("[data-cps]");
  const keys = new Map(
    [...stage.querySelectorAll<HTMLElement>("[data-key]")].map((key) => [
      key.dataset["key"]!,
      key,
    ]),
  );
  const buttons = new Map(
    [...stage.querySelectorAll<HTMLElement>("[data-button]")].map((button) => [
      Number(button.dataset["button"]),
      button,
    ]),
  );
  const clicks: number[] = [];
  let hovered = false;
  let decay: number | undefined;

  const showClicks = () => {
    const now = performance.now();
    while (clicks.length > 0 && now - clicks[0]! > CLICK_WINDOW_MS) {
      clicks.shift();
    }
    setText(cps, `${clicks.length} CPS`);
    if (clicks.length === 0 && decay !== undefined) {
      clearInterval(decay);
      decay = undefined;
    }
  };

  const listening = () => hovered || stage === document.activeElement;

  const press = (element: HTMLElement | undefined, down: boolean) => {
    element?.toggleAttribute("data-pressed", down);
  };

  stage.addEventListener("pointerenter", () => (hovered = true));
  stage.addEventListener("pointerleave", () => {
    hovered = false;
    buttons.forEach((button) => press(button, false));
  });
  stage.addEventListener("contextmenu", (event) => event.preventDefault());
  stage.addEventListener("pointerdown", (event) => {
    press(buttons.get(event.button), true);
    if (event.button === 0) {
      clicks.push(performance.now());
      showClicks();
      decay ??= window.setInterval(showClicks, CLICK_WINDOW_MS / 4);
    }
  });
  stage.addEventListener("pointerup", (event) =>
    press(buttons.get(event.button), false),
  );
  document.addEventListener("keydown", (event) => {
    if (
      !KEYS.has(event.code) ||
      !listening() ||
      event.ctrlKey ||
      event.metaKey
    ) {
      return;
    }
    event.preventDefault();
    press(keys.get(event.code), true);
  });
  document.addEventListener("keyup", (event) =>
    press(keys.get(event.code), false),
  );
  window.addEventListener("blur", () =>
    keys.forEach((key) => press(key, false)),
  );
}

shareHudChoices();
for (const stage of document.querySelectorAll<HTMLElement>(
  "[data-keystrokes]",
)) {
  tickClock(stage);
  pressKeys(stage);
}

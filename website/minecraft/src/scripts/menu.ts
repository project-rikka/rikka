import { Glide } from "./glide";

const MENU_KEY = "ShiftRight";

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.matches(
        'input:not([type="radio"], [type="checkbox"]), textarea, select',
      ))
  );
}

function required<T extends Element>(root: ParentNode, selector: string): T {
  const element = root.querySelector<T>(selector);
  if (element === null) {
    throw new Error(`menu: no ${selector}`);
  }
  return element;
}

function slideNavigation(menu: HTMLElement): void {
  const nav = required<HTMLElement>(menu, "[data-nav]");
  const place = () => {
    const chosen = nav.querySelector<HTMLInputElement>("input:checked");
    const item = chosen?.closest<HTMLElement>("label");
    if (!item) {
      return;
    }
    nav.style.setProperty("--pill-top", `${item.offsetTop}px`);
    nav.style.setProperty("--pill-height", `${item.offsetHeight}px`);
    nav.dataset["pill"] = "";
  };
  nav.addEventListener("change", place);
  new ResizeObserver(place).observe(nav);
}

function filterMods(menu: HTMLElement): void {
  const search = required<HTMLInputElement>(menu, "[data-mod-search]");
  const grid = required<HTMLElement>(menu, "[data-mod-grid]");
  const empty = required<HTMLElement>(menu, "[data-mods-empty]");
  const cards = [...grid.querySelectorAll<HTMLElement>("[data-mod]")];
  const glide = new Glide(grid, cards);

  const settle = () => {
    empty.hidden = glide.play() > 0;
  };

  search.hidden = false;
  search.addEventListener("input", () => {
    const query = search.value.trim().toLocaleLowerCase("en");
    for (const card of cards) {
      card.hidden = query !== "" && !card.dataset["name"]!.includes(query);
    }
    settle();
  });
  menu.addEventListener("change", (event) => {
    if (
      event.target instanceof HTMLInputElement &&
      event.target.name === "menu-category"
    ) {
      settle();
    }
  });
}

function openAndClose(menu: HTMLElement): void {
  const screen = required<HTMLElement>(document, "[data-game]");
  const reopen = required<HTMLButtonElement>(screen, "[data-menu-open]");
  const close = required<HTMLButtonElement>(menu, "[data-menu-close]");
  let onScreen = false;

  const isOpen = () => !("closed" in menu.dataset);

  const hide = () => {
    const hadFocus = menu.contains(document.activeElement);
    menu.dataset["closed"] = "";
    menu.inert = true;
    reopen.hidden = false;
    if (hadFocus) {
      reopen.focus({ preventScroll: true });
    }
  };

  const show = () => {
    const hadFocus = reopen === document.activeElement;
    delete menu.dataset["closed"];
    menu.inert = false;
    reopen.hidden = true;
    if (hadFocus) {
      close.focus({ preventScroll: true });
    }
  };

  close.addEventListener("click", hide);
  reopen.addEventListener("click", show);
  menu.addEventListener("keydown", (event) => {
    const clearsSearch =
      event.target instanceof HTMLInputElement &&
      event.target.type === "search" &&
      event.target.value !== "";
    if (event.key === "Escape" && !clearsSearch) {
      hide();
    }
  });
  new IntersectionObserver(([entry]) => {
    onScreen = entry?.isIntersecting ?? false;
  }).observe(screen);
  document.addEventListener("keydown", (event) => {
    if (event.code !== MENU_KEY || !onScreen || isTyping(event.target)) {
      return;
    }
    if (isOpen()) {
      hide();
    } else {
      show();
    }
  });
}

for (const menu of document.querySelectorAll<HTMLElement>("[data-menu]")) {
  slideNavigation(menu);
  filterMods(menu);
  openAndClose(menu);
}

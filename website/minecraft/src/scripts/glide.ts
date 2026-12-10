interface Spot {
  readonly left: number;
  readonly top: number;
  readonly width: number;
}

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

function shown(item: HTMLElement): boolean {
  return item.offsetParent !== null;
}

function spotOf(item: HTMLElement): Spot {
  return {
    left: item.offsetLeft,
    top: item.offsetTop,
    width: item.offsetWidth,
  };
}

function motionTokens(): KeyframeAnimationOptions {
  const tokens = getComputedStyle(document.documentElement);
  return {
    duration: parseFloat(tokens.getPropertyValue("--slow")),
    easing: tokens.getPropertyValue("--ease").trim(),
  };
}

export class Glide {
  readonly #container: HTMLElement;
  readonly #items: readonly HTMLElement[];
  #spots = new Map<HTMLElement, Spot>();

  constructor(container: HTMLElement, items: readonly HTMLElement[]) {
    this.#container = container;
    this.#items = items;
    this.remember();
    new ResizeObserver(() => this.remember()).observe(container);
  }

  remember(): void {
    this.#spots = new Map(
      this.#items.filter(shown).map((item) => [item, spotOf(item)]),
    );
  }

  play(): number {
    const before = this.#spots;
    this.remember();
    if (reducedMotion.matches) {
      return this.#spots.size;
    }
    const motion = motionTokens();
    for (const [item, spot] of this.#spots) {
      const was = before.get(item);
      if (was === undefined) {
        item.animate(
          [
            { opacity: 0, scale: 0.92 },
            { opacity: 1, scale: 1 },
          ],
          motion,
        );
      } else if (was.left !== spot.left || was.top !== spot.top) {
        item.animate(
          [
            { translate: `${was.left - spot.left}px ${was.top - spot.top}px` },
            { translate: "0 0" },
          ],
          motion,
        );
      }
    }
    for (const [item, spot] of before) {
      if (!this.#spots.has(item)) {
        this.#leave(item, spot, motion);
      }
    }
    return this.#spots.size;
  }

  #leave(
    item: HTMLElement,
    spot: Spot,
    motion: KeyframeAnimationOptions,
  ): void {
    const ghost = item.cloneNode(true) as HTMLElement;
    ghost.hidden = false;
    ghost.inert = true;
    ghost.removeAttribute("data-mod");
    ghost.style.cssText = `position: absolute; display: grid; left: ${spot.left}px; top: ${spot.top}px; width: ${spot.width}px; margin: 0; pointer-events: none;`;
    this.#container.append(ghost);
    ghost
      .animate(
        [
          { opacity: 1, scale: 1 },
          { opacity: 0, scale: 0.92 },
        ],
        { ...motion, fill: "forwards" },
      )
      .finished.finally(() => ghost.remove());
  }
}

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

import { RESTYLE_OPTIONS, RESTYLE_SOURCE } from "resource://gre/modules/RikkaRestyle.sys.mjs";

let compiled = null;

function compile(source) {
  if (compiled?.source !== source) {
    const url = `data:text/javascript;charset=utf-8,${encodeURIComponent(source)}`;
    const entry = {
      source,
      script: null,
      promise: ChromeUtils.compileScript(url, { hasReturnValue: true, filename: "<rikka restyler>" }),
    };
    entry.promise.then(
      script => {
        entry.script = script;
      },
      error => console.error(error)
    );
    compiled = entry;
  }
  return compiled;
}

function siteOf(uri) {
  try {
    return Services.eTLD.getSchemelessSite(uri);
  } catch {
    try {
      return uri?.host ?? "";
    } catch {
      return "";
    }
  }
}

function topSiteOf(document, own) {
  try {
    const key = document.cookieJarSettings?.partitionKey ?? "";
    return (key && ChromeUtils.getBaseDomainFromPartitionKey(key)) || own;
  } catch {
    return own;
  }
}

const SHEET_LEVELS = ["agent", "user", "author"];

export class RikkaRestyleChild extends JSWindowActorChild {
  #controller = null;
  #document = null;
  #sheets = 0;
  #shared = event => this.#sharedChanged(event);
  #listening = false;

  handleEvent(event) {
    if (event.type === "DOMDocElementInserted") {
      if (event.target === this.document) {
        this.#end();
        this.#begin();
      }
      return;
    }
    if (!this.#controller || event.target !== this.#document) {
      return;
    }
    try {
      switch (event.type) {
        case "StyleSheetApplicableStateChanged":
          this.#controller.sheetChanged(event.stylesheet, event.applicable);
          return;
        case "StyleSheetRemoved":
          this.#controller.sheetRemoved(event.stylesheet);
          return;
      }
    } catch (error) {
      console.error(error);
    }
  }

  didDestroy() {
    this.#end();
    if (this.#listening) {
      Services.cpmm.sharedData.removeEventListener("change", this.#shared);
      this.#listening = false;
    }
  }

  #listen() {
    if (!this.#listening) {
      Services.cpmm.sharedData.addEventListener("change", this.#shared);
      this.#listening = true;
    }
  }

  #sharedChanged(event) {
    const keys = event.changedKeys ?? [];
    if (keys.includes(RESTYLE_SOURCE)) {
      this.#end();
      this.#begin();
      return;
    }
    if (keys.includes(RESTYLE_OPTIONS) && this.#controller) {
      try {
        this.#controller.update(this.#options());
      } catch (error) {
        console.error(error);
      }
    }
  }

  #options() {
    return Services.cpmm.sharedData.get(RESTYLE_OPTIONS) ?? null;
  }

  #begin() {
    this.#listen();
    const source = Services.cpmm.sharedData.get(RESTYLE_SOURCE);
    const document = this.document;
    if (typeof source !== "string" || !source || !document || !this.contentWindow) {
      return;
    }
    const entry = compile(source);
    if (entry.script) {
      this.#launch(entry, document);
      return;
    }
    const launched = entry.promise.then(() => this.#launch(entry, document));
    document.blockParsing(launched, { blockScriptCreated: true });
  }

  #launch(entry, document) {
    const window = this.contentWindow;
    if (this.#controller || entry !== compiled || document !== this.document || !window) {
      return;
    }
    try {
      const sandbox = Cu.Sandbox(Services.scriptSecurityManager.getSystemPrincipal(), {
        sandboxName: "rikka restyler",
        sandboxPrototype: window,
        sameZoneAs: window,
        wantXrays: true,
      });
      const program = entry.script.executeInGlobal(sandbox, { reportExceptions: true });
      document.styleSheetChangeEventsEnabled = true;
      this.#document = document;
      this.#controller = program(this.#host(window, document));
    } catch (error) {
      console.error(error);
      this.#end();
    }
  }

  #end() {
    const controller = this.#controller;
    const document = this.#document;
    this.#controller = null;
    this.#document = null;
    try {
      controller?.stop();
      if (document) {
        document.styleSheetChangeEventsEnabled = false;
      }
    } catch (error) {
      console.error(error);
    }
  }

  #host(window, document) {
    const site = siteOf(document.documentURIObject);
    const top = this.browsingContext === this.browsingContext.top;
    const utils = window.windowUtils;
    const levels = { agent: utils.AGENT_SHEET, user: utils.USER_SHEET, author: utils.AUTHOR_SHEET };
    return {
      window,
      document,
      options: this.#options(),
      top,
      site,
      topSite: top ? site : topSiteOf(document, site),
      inspector: InspectorUtils,
      className: object => ChromeUtils.getClassName(object),
      exportFunction: (fn, target, options) => Cu.exportFunction(fn, target, options),
      waive: object => Cu.waiveXrays(object),
      addSheet: (text, level) => {
        if (!SHEET_LEVELS.includes(level)) {
          throw new Error(`unknown sheet level ${level}`);
        }
        this.#sheets += 1;
        const url = `data:text/css;charset=utf-8,${encodeURIComponent(`/*${this.#sheets}*/\n${text}`)}`;
        utils.loadSheetUsingURIString(url, levels[level]);
        return {
          remove: () => {
            try {
              utils.removeSheetUsingURIString(url, levels[level]);
            } catch (error) {
              console.debug(`restyle sheet already gone: ${error}`);
            }
          },
        };
      },
    };
  }
}

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

const lazy = {};

ChromeUtils.defineESModuleGetters(lazy, {
  EventDispatcher: "resource://gre/modules/Messaging.sys.mjs",
});

const EVENTS = ["Rikka:Restyle:Set"];

export const RESTYLE_SOURCE = "rikka-restyle:source";
export const RESTYLE_OPTIONS = "rikka-restyle:options";

function publish(restyler) {
  const shared = Services.ppmm.sharedData;
  if (!restyler) {
    shared.delete(RESTYLE_SOURCE);
    shared.delete(RESTYLE_OPTIONS);
  } else {
    const source = String(restyler.source ?? "");
    if (shared.get(RESTYLE_SOURCE) !== source) {
      shared.set(RESTYLE_SOURCE, source);
    }
    shared.set(RESTYLE_OPTIONS, restyler.options ?? null);
  }
  shared.flush();
}

export class RikkaRestyle {
  start() {
    ChromeUtils.registerWindowActor("RikkaRestyle", {
      child: {
        esModuleURI: "resource://gre/modules/RikkaRestyleChild.sys.mjs",
        events: {
          DOMDocElementInserted: { capture: true },
          StyleSheetApplicableStateChanged: { mozSystemGroup: true, createActor: false },
          StyleSheetRemoved: { mozSystemGroup: true, createActor: false },
        },
      },
      allFrames: true,
      messageManagerGroups: ["browsers"],
      safeForUntrustedWebProcess: true,
    });
    lazy.EventDispatcher.instance.registerListener(this, EVENTS);
  }

  onEvent(event, data, callback) {
    if (event !== "Rikka:Restyle:Set") {
      return;
    }
    try {
      publish(data?.restyler ?? null);
      callback?.onSuccess();
    } catch (error) {
      callback?.onError(String(error?.message ?? error));
    }
  }
}

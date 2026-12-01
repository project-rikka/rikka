/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaKeyboard_h
#define mozilla_rikka_RikkaKeyboard_h

#include "mozilla/EventForwards.h"
#include "nsString.h"

namespace mozilla::rikka {

Modifiers ModifiersFromWire(uint8_t aModifiers);

void InitKeyboardEvent(WidgetKeyboardEvent& aEvent, uint32_t aXkbCode,
                       const nsACString& aKey, uint8_t aModifiers,
                       bool aRepeat);

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaKeyboard_h

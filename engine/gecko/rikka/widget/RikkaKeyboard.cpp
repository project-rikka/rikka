/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaKeyboard.h"

#include "Wire.h"
#include "mozilla/TextEvents.h"
#include "mozilla/dom/KeyboardEventBinding.h"

namespace mozilla::rikka {

namespace KeyboardEvent_Binding = dom::KeyboardEvent_Binding;

static CodeNameIndex CodeFromXkb(uint32_t aXkbCode) {
  switch (aXkbCode) {
#define NS_NATIVE_KEY_TO_DOM_CODE_NAME_INDEX(aNativeKey, aCodeNameIndex) \
  case aNativeKey:                                                       \
    return aCodeNameIndex;

#include "NativeKeyToDOMCodeName.inc"

#undef NS_NATIVE_KEY_TO_DOM_CODE_NAME_INDEX
    default:
      return CODE_NAME_INDEX_UNKNOWN;
  }
}

static uint32_t KeyCodeOfPunctuation(char16_t aCharacter) {
  switch (aCharacter) {
    case ' ':
      return KeyboardEvent_Binding::DOM_VK_SPACE;
    case ';':
      return KeyboardEvent_Binding::DOM_VK_SEMICOLON;
    case '=':
      return KeyboardEvent_Binding::DOM_VK_EQUALS;
    case ',':
      return KeyboardEvent_Binding::DOM_VK_COMMA;
    case '-':
      return KeyboardEvent_Binding::DOM_VK_HYPHEN_MINUS;
    case '.':
      return KeyboardEvent_Binding::DOM_VK_PERIOD;
    case '/':
      return KeyboardEvent_Binding::DOM_VK_SLASH;
    case '`':
      return KeyboardEvent_Binding::DOM_VK_BACK_QUOTE;
    case '[':
      return KeyboardEvent_Binding::DOM_VK_OPEN_BRACKET;
    case '\\':
      return KeyboardEvent_Binding::DOM_VK_BACK_SLASH;
    case ']':
      return KeyboardEvent_Binding::DOM_VK_CLOSE_BRACKET;
    case '\'':
      return KeyboardEvent_Binding::DOM_VK_QUOTE;
    default:
      return 0;
  }
}

static uint32_t KeyCodeOfPhysicalKey(CodeNameIndex aCode) {
  if (aCode >= CODE_NAME_INDEX_KeyA && aCode <= CODE_NAME_INDEX_KeyZ) {
    return KeyboardEvent_Binding::DOM_VK_A + (aCode - CODE_NAME_INDEX_KeyA);
  }
  if (aCode >= CODE_NAME_INDEX_Digit0 && aCode <= CODE_NAME_INDEX_Digit9) {
    return KeyboardEvent_Binding::DOM_VK_0 + (aCode - CODE_NAME_INDEX_Digit0);
  }
  return WidgetKeyboardEvent::GetFallbackKeyCodeOfPunctuationKey(aCode);
}

static uint32_t KeyCodeOfPrintable(const nsAString& aValue,
                                   CodeNameIndex aCode) {
  if (aValue.Length() == 1) {
    char16_t character = aValue[0];
    if (character >= 'a' && character <= 'z') {
      return KeyboardEvent_Binding::DOM_VK_A + (character - 'a');
    }
    if (character >= 'A' && character <= 'Z') {
      return KeyboardEvent_Binding::DOM_VK_A + (character - 'A');
    }
    if (character >= '0' && character <= '9') {
      return KeyboardEvent_Binding::DOM_VK_0 + (character - '0');
    }
  }
  if (uint32_t physical = KeyCodeOfPhysicalKey(aCode)) {
    return physical;
  }
  return aValue.Length() == 1 ? KeyCodeOfPunctuation(aValue[0]) : 0;
}

Modifiers ModifiersFromWire(uint8_t aModifiers) {
  Modifiers modifiers = MODIFIER_NONE;
  if (aModifiers & kShift) {
    modifiers |= MODIFIER_SHIFT;
  }
  if (aModifiers & kControl) {
    modifiers |= MODIFIER_CONTROL;
  }
  if (aModifiers & kAlt) {
    modifiers |= MODIFIER_ALT;
  }
  if (aModifiers & kLogo) {
    modifiers |= MODIFIER_META;
  }
  return modifiers;
}

void InitKeyboardEvent(WidgetKeyboardEvent& aEvent, uint32_t aXkbCode,
                       const nsACString& aKey, uint8_t aModifiers,
                       bool aRepeat) {
  NS_ConvertUTF8toUTF16 value(aKey);
  aEvent.mCodeNameIndex = CodeFromXkb(aXkbCode);
  aEvent.mKeyNameIndex = WidgetKeyboardEvent::GetKeyNameIndex(value);
  if (aEvent.mKeyNameIndex == KEY_NAME_INDEX_USE_STRING) {
    aEvent.mKeyValue = value;
    aEvent.mKeyCode = KeyCodeOfPrintable(value, aEvent.mCodeNameIndex);
  } else {
    aEvent.mKeyCode =
        WidgetKeyboardEvent::ComputeKeyCodeFromKeyNameIndex(aEvent.mKeyNameIndex);
  }
  aEvent.mLocation =
      WidgetKeyboardEvent::ComputeLocationFromCodeValue(aEvent.mCodeNameIndex);
  aEvent.mModifiers = ModifiersFromWire(aModifiers);
  aEvent.mIsRepeat = aRepeat;
}

}  // namespace mozilla::rikka

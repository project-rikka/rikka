/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaTextInput_h
#define mozilla_rikka_RikkaTextInput_h

#include "Units.h"
#include "mozilla/Maybe.h"
#include "mozilla/TextEventDispatcherListener.h"
#include "nsString.h"

namespace mozilla::rikka {

class RikkaWidget;

struct PreeditCursor {
  uint32_t mStart = 0;
  uint32_t mEnd = 0;
};

class RikkaTextInput final : public widget::TextEventDispatcherListener {
 public:
  NS_DECL_ISUPPORTS

  explicit RikkaTextInput(RikkaWidget* aWidget) : mWidget(aWidget) {}

  NS_IMETHOD NotifyIME(widget::TextEventDispatcher* aTextEventDispatcher,
                       const widget::IMENotification& aNotification) override;
  NS_IMETHOD_(widget::IMENotificationRequests)
  GetIMENotificationRequests() override;
  NS_IMETHOD_(void)
  OnRemovedFrom(widget::TextEventDispatcher* aTextEventDispatcher) override {}
  NS_IMETHOD_(void)
  WillDispatchKeyboardEvent(widget::TextEventDispatcher* aTextEventDispatcher,
                            WidgetKeyboardEvent& aKeyboardEvent,
                            uint32_t aIndexOfKeypress, void* aData) override {}

  bool IsFocused() const { return mFocused; }
  void Detach() { mWidget = nullptr; }

  MOZ_CAN_RUN_SCRIPT_BOUNDARY void DispatchKey(bool aPressed, uint32_t aCode,
                                               const nsACString& aKey,
                                               uint8_t aModifiers,
                                               bool aRepeat);
  MOZ_CAN_RUN_SCRIPT_BOUNDARY void Preedit(const nsACString& aText,
                                           const Maybe<PreeditCursor>& aCursor);
  MOZ_CAN_RUN_SCRIPT_BOUNDARY void Commit(const nsACString& aText);

 private:
  ~RikkaTextInput() = default;

  void UpdateCaret();

  RikkaWidget* mWidget;
  bool mFocused = false;
  Maybe<uint32_t> mSelectionStart;
  Maybe<LayoutDeviceIntRect> mSentCaret;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaTextInput_h

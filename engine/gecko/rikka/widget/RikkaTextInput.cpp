/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaTextInput.h"

#include "RikkaKeyboard.h"
#include "RikkaWidget.h"
#include "mozilla/TextEventDispatcher.h"
#include "mozilla/TextEvents.h"
#include "mozilla/TextRange.h"
#include "nsReadableUtils.h"

namespace mozilla::rikka {

using widget::IMENotification;
using widget::IMENotificationRequest;
using widget::IMENotificationRequests;
using widget::TextEventDispatcher;

NS_IMPL_ISUPPORTS(RikkaTextInput, widget::TextEventDispatcherListener,
                  nsISupportsWeakReference)

static uint32_t Utf16Offset(const nsACString& aText, uint32_t aByteOffset) {
  const uint32_t bounded = std::min<uint32_t>(aByteOffset, aText.Length());
  return NS_ConvertUTF8toUTF16(Substring(aText, 0, bounded)).Length();
}

NS_IMETHODIMP
RikkaTextInput::NotifyIME(TextEventDispatcher* aTextEventDispatcher,
                          const IMENotification& aNotification) {
  switch (aNotification.mMessage) {
    case widget::NOTIFY_IME_OF_FOCUS:
      mFocused = true;
      if (mWidget) {
        mWidget->SendTextInputState();
      }
      UpdateCaret();
      break;
    case widget::NOTIFY_IME_OF_BLUR:
      mFocused = false;
      mSelectionStart.reset();
      mSentCaret.reset();
      if (mWidget) {
        mWidget->SendTextInputState();
      }
      break;
    case widget::NOTIFY_IME_OF_SELECTION_CHANGE:
      if (aNotification.mSelectionChangeData.HasRange()) {
        mSelectionStart =
            Some(aNotification.mSelectionChangeData.StartOffset());
      } else {
        mSelectionStart.reset();
      }
      UpdateCaret();
      break;
    case widget::NOTIFY_IME_OF_POSITION_CHANGE:
    case widget::NOTIFY_IME_OF_COMPOSITION_EVENT_HANDLED:
      UpdateCaret();
      break;
    case widget::REQUEST_TO_COMMIT_COMPOSITION:
      if (aTextEventDispatcher->IsComposing()) {
        nsEventStatus status = nsEventStatus_eIgnore;
        aTextEventDispatcher->CommitComposition(status);
      }
      break;
    case widget::REQUEST_TO_CANCEL_COMPOSITION:
      if (aTextEventDispatcher->IsComposing()) {
        nsEventStatus status = nsEventStatus_eIgnore;
        aTextEventDispatcher->CommitComposition(status, &EmptyString());
      }
      break;
    default:
      break;
  }
  return NS_OK;
}

NS_IMETHODIMP_(IMENotificationRequests)
RikkaTextInput::GetIMENotificationRequests() {
  return IMENotificationRequests{IMENotificationRequest::PositionChange};
}

void RikkaTextInput::UpdateCaret() {
  if (!mWidget || !mFocused || !mSelectionStart) {
    return;
  }
  RefPtr<RikkaWidget> widget = mWidget;
  WidgetQueryContentEvent query(true, eQueryCaretRect, widget);
  query.InitForQueryCaretRect(*mSelectionStart);
  widget->DispatchEvent(&query);
  if (query.Failed()) {
    return;
  }
  LayoutDeviceIntRect rect = query.mReply->mRect;
  rect.height = std::max(rect.height, 1);
  if (mSentCaret == Some(rect)) {
    return;
  }
  if (Display* display = Display::Get()) {
    display->Send(
        PacketWriter::For(GeckoOp::Caret)
            .U32(widget->View())
            .Rect(DeviceRect{rect.x, rect.y, rect.width, rect.height}));
    mSentCaret = Some(rect);
  }
}

void RikkaTextInput::DispatchKey(bool aPressed, uint32_t aCode,
                                 const nsACString& aKey, uint8_t aModifiers,
                                 bool aRepeat) {
  if (!mWidget) {
    return;
  }
  RefPtr<RikkaWidget> widget = mWidget;
  RefPtr<TextEventDispatcher> dispatcher = widget->GetTextEventDispatcher();
  if (NS_FAILED(dispatcher->BeginNativeInputTransaction())) {
    return;
  }
  const EventMessage message = aPressed ? eKeyDown : eKeyUp;
  WidgetKeyboardEvent event(true, message, widget);
  InitKeyboardEvent(event, aCode, aKey, aModifiers, aRepeat);
  nsEventStatus status = nsEventStatus_eIgnore;
  const bool dispatched =
      dispatcher->DispatchKeyboardEvent(message, event, status);
  if (aPressed && dispatched && status != nsEventStatus_eConsumeNoDefault &&
      !widget->Destroyed()) {
    dispatcher->MaybeDispatchKeypressEvents(event, status);
  }
}

void RikkaTextInput::Preedit(const nsACString& aText,
                             const Maybe<PreeditCursor>& aCursor) {
  if (!mWidget) {
    return;
  }
  RefPtr<RikkaWidget> widget = mWidget;
  RefPtr<TextEventDispatcher> dispatcher = widget->GetTextEventDispatcher();
  if (NS_FAILED(dispatcher->BeginNativeInputTransaction())) {
    return;
  }
  nsEventStatus status = nsEventStatus_eIgnore;
  if (aText.IsEmpty()) {
    if (dispatcher->IsComposing()) {
      dispatcher->CommitComposition(status, &EmptyString());
    }
    return;
  }
  NS_ConvertUTF8toUTF16 text(aText);
  const uint32_t length = text.Length();
  uint32_t selectedStart = length;
  uint32_t selectedEnd = length;
  if (aCursor) {
    selectedStart = Utf16Offset(aText, aCursor->mStart);
    selectedEnd = std::max(selectedStart, Utf16Offset(aText, aCursor->mEnd));
  }
  if (NS_FAILED(dispatcher->SetPendingCompositionString(text))) {
    return;
  }
  if (selectedStart > 0) {
    dispatcher->AppendClauseToPendingComposition(selectedStart,
                                                 TextRangeType::eRawClause);
  }
  if (selectedEnd > selectedStart) {
    dispatcher->AppendClauseToPendingComposition(
        selectedEnd - selectedStart, TextRangeType::eSelectedRawClause);
  }
  if (length > selectedEnd) {
    dispatcher->AppendClauseToPendingComposition(length - selectedEnd,
                                                 TextRangeType::eRawClause);
  }
  dispatcher->SetCaretInPendingComposition(selectedStart, 0);
  dispatcher->FlushPendingComposition(status);
}

void RikkaTextInput::Commit(const nsACString& aText) {
  if (!mWidget) {
    return;
  }
  RefPtr<RikkaWidget> widget = mWidget;
  RefPtr<TextEventDispatcher> dispatcher = widget->GetTextEventDispatcher();
  if (NS_FAILED(dispatcher->BeginNativeInputTransaction())) {
    return;
  }
  nsEventStatus status = nsEventStatus_eIgnore;
  NS_ConvertUTF8toUTF16 text(aText);
  dispatcher->CommitComposition(status, &text);
}

}  // namespace mozilla::rikka

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaWidget.h"

#include <cmath>
#include <memory>

#include "InputData.h"
#include "RikkaDragService.h"
#include "RikkaKeyboard.h"
#include "RikkaTextInput.h"
#include "RikkaTransfer.h"
#include "RikkaVsyncSource.h"
#include "UnitTransforms.h"
#include "VsyncDispatcher.h"
#include "imgIContainer.h"
#include "mozilla/MouseEvents.h"
#include "mozilla/PresShell.h"
#include "mozilla/StaticPrefs_apz.h"
#include "mozilla/StaticPrefs_general.h"
#include "mozilla/StaticPrefs_ui.h"
#include "mozilla/TextEvents.h"
#include "mozilla/dom/MouseEventBinding.h"
#include "mozilla/dom/WheelEventBinding.h"
#include "mozilla/gfx/2D.h"
#include "mozilla/ipc/FileDescriptor.h"
#include "mozilla/widget/CompositorWidget.h"
#include "mozilla/widget/PlatformWidgetTypes.h"

namespace mozilla::rikka {

namespace {

constexpr double kLegacyLinesPerNotch = 3.0;
constexpr double kDoubleClickMs = 400.0;
constexpr double kDoubleClickDistance = 5.0;
constexpr uint32_t kMaxClicks = 3;
constexpr int32_t kMaxCursorSize = 128;

int16_t ButtonFlag(Button aButton) {
  switch (aButton) {
    case Button::Primary:
      return MouseButtonsFlag::ePrimaryFlag;
    case Button::Middle:
      return MouseButtonsFlag::eMiddleFlag;
    case Button::Secondary:
      return MouseButtonsFlag::eSecondaryFlag;
  }
  return 0;
}

int16_t DomButton(Button aButton) {
  switch (aButton) {
    case Button::Primary:
      return MouseButton::ePrimary;
    case Button::Middle:
      return MouseButton::eMiddle;
    case Button::Secondary:
      return MouseButton::eSecondary;
  }
  return MouseButton::ePrimary;
}

const char* CssCursor(nsCursor aCursor) {
  switch (aCursor) {
    case eCursor_wait:
      return "wait";
    case eCursor_select:
      return "text";
    case eCursor_hyperlink:
      return "pointer";
    case eCursor_n_resize:
      return "n-resize";
    case eCursor_s_resize:
      return "s-resize";
    case eCursor_w_resize:
      return "w-resize";
    case eCursor_e_resize:
      return "e-resize";
    case eCursor_nw_resize:
      return "nw-resize";
    case eCursor_se_resize:
      return "se-resize";
    case eCursor_ne_resize:
      return "ne-resize";
    case eCursor_sw_resize:
      return "sw-resize";
    case eCursor_crosshair:
      return "crosshair";
    case eCursor_move:
      return "move";
    case eCursor_help:
      return "help";
    case eCursor_copy:
      return "copy";
    case eCursor_alias:
      return "alias";
    case eCursor_context_menu:
      return "context-menu";
    case eCursor_cell:
      return "cell";
    case eCursor_grab:
      return "grab";
    case eCursor_grabbing:
      return "grabbing";
    case eCursor_spinning:
      return "progress";
    case eCursor_zoom_in:
      return "zoom-in";
    case eCursor_zoom_out:
      return "zoom-out";
    case eCursor_not_allowed:
      return "not-allowed";
    case eCursor_col_resize:
      return "col-resize";
    case eCursor_row_resize:
      return "row-resize";
    case eCursor_no_drop:
      return "no-drop";
    case eCursor_vertical_text:
      return "vertical-text";
    case eCursor_all_scroll:
      return "all-scroll";
    case eCursor_nesw_resize:
      return "nesw-resize";
    case eCursor_nwse_resize:
      return "nwse-resize";
    case eCursor_ns_resize:
      return "ns-resize";
    case eCursor_ew_resize:
      return "ew-resize";
    case eCursor_none:
      return "none";
    default:
      return "default";
  }
}

Purpose PurposeOf(const widget::InputContext& aContext) {
  if (aContext.mIMEState.mEnabled == widget::IMEEnabled::Password) {
    return Purpose::Password;
  }
  const nsString& type = aContext.mHTMLInputType;
  if (type.EqualsLiteral("email")) {
    return Purpose::Email;
  }
  if (type.EqualsLiteral("url")) {
    return Purpose::Url;
  }
  if (type.EqualsLiteral("tel")) {
    return Purpose::Phone;
  }
  if (type.EqualsLiteral("number")) {
    return Purpose::Number;
  }
  if (type.EqualsLiteral("date") || type.EqualsLiteral("month") ||
      type.EqualsLiteral("week")) {
    return Purpose::Date;
  }
  if (type.EqualsLiteral("time")) {
    return Purpose::Time;
  }
  if (type.EqualsLiteral("datetime-local")) {
    return Purpose::Datetime;
  }
  const nsString& mode = aContext.mHTMLInputMode;
  if (mode.EqualsLiteral("numeric")) {
    return Purpose::Digits;
  }
  if (mode.EqualsLiteral("decimal")) {
    return Purpose::Number;
  }
  if (mode.EqualsLiteral("tel")) {
    return Purpose::Phone;
  }
  if (mode.EqualsLiteral("email")) {
    return Purpose::Email;
  }
  if (mode.EqualsLiteral("url")) {
    return Purpose::Url;
  }
  return Purpose::Normal;
}

uint32_t HintsOf(const widget::InputContext& aContext) {
  uint32_t hints = 0;
  if (aContext.mIMEState.mEnabled == widget::IMEEnabled::Password) {
    hints |= kHintSensitive;
  }
  if (aContext.mHTMLInputType.EqualsLiteral("textarea")) {
    hints |= kHintMultiline;
  }
  const nsString& capitalize = aContext.mAutocapitalize;
  if (!capitalize.IsEmpty() && !capitalize.EqualsLiteral("off") &&
      !capitalize.EqualsLiteral("none")) {
    hints |= kHintAutoCapitalization;
  }
  return hints;
}

}  // namespace

RikkaWidget::RikkaWidget(const ViewOpening& aOpening)
    : mView(aOpening.mId),
      mScale(aOpening.mScale > 0 ? aOpening.mScale : 1.0),
      mBounds(0, 0, int32_t(aOpening.mWidth), int32_t(aOpening.mHeight)) {
  mWidgetType = WidgetType::Native;
}

RikkaWidget::~RikkaWidget() { Destroy(); }

RikkaWidget* RikkaWidget::FromWidget(nsIWidget* aWidget) {
  if (!aWidget || !IsEmbedding()) {
    return nullptr;
  }
  nsIWidget* topLevel = aWidget->GetTopLevelWidget();
  if (!topLevel || !topLevel->IsNativeWidget()) {
    return nullptr;
  }
  return static_cast<RikkaWidget*>(topLevel);
}

nsresult RikkaWidget::Create(nsIWidget* aParent,
                             const LayoutDeviceIntRect& aRect,
                             const widget::InitData& aInitData) {
  BaseCreate(aParent, aInitData);
  Display* display = Display::Get();
  if (!display) {
    return NS_ERROR_FAILURE;
  }
  mTextInput = new RikkaTextInput(this);
  mVsyncSource = new RikkaVsyncSource(mView);
  mVsyncDispatcher = new VsyncDispatcher(mVsyncSource);
  display->AddWidget(mView, this);
  display->AddVsync(mView, mVsyncSource);
  display->ViewGeometry(mView, mBounds.Size(), mScale);
  display->Send(PacketWriter::For(GeckoOp::ViewCreated).U32(mView));
  return NS_OK;
}

void RikkaWidget::Destroy() {
  if (mDestroyed) {
    return;
  }
  mDestroyed = true;
  if (Display* display = Display::Get()) {
    display->RemoveVsync(mView);
    display->RemoveWidget(mView);
    display->Send(PacketWriter::For(GeckoOp::ViewDestroyed).U32(mView));
  }
  if (mVsyncSource) {
    mVsyncSource->Shutdown();
  }
  if (mTextInput) {
    mTextInput->Detach();
  }
  nsIWidget::OnDestroy();
  nsIWidget::Destroy();
}

void RikkaWidget::GetCompositorWidgetInitData(
    widget::CompositorWidgetInitData* aInitData) {
  UniqueFileHandle ours;
  UniqueFileHandle theirs;
  Display* display = Display::Get();
  if (display && MakeSocketPair(&ours, &theirs)) {
    display->Send(
        PacketWriter::For(GeckoOp::Surface).U32(mView).Fd(theirs.get()));
  } else {
    NS_WARNING("Failed to open a Rikka surface");
    ours = nullptr;
  }
  *aInitData = widget::RikkaCompositorWidgetInitData(
      ipc::FileDescriptor(std::move(ours)), mBounds.Size());
}

void RikkaWidget::SetCompositorWidgetDelegate(
    widget::CompositorWidgetDelegate* aDelegate) {
  mCompositorWidgetDelegate = aDelegate;
}

void RikkaWidget::CreateCompositorVsyncDispatcher() {
  if (!mCompositorVsyncDispatcherLock) {
    mCompositorVsyncDispatcherLock =
        std::make_unique<Mutex>("mCompositorVsyncDispatcherLock");
  }
  MutexAutoLock lock(*mCompositorVsyncDispatcherLock);
  if (!mCompositorVsyncDispatcher) {
    mCompositorVsyncDispatcher =
        new CompositorVsyncDispatcher(mVsyncDispatcher);
  }
}

RefPtr<VsyncDispatcher> RikkaWidget::GetVsyncDispatcher() {
  return mVsyncDispatcher;
}

void RikkaWidget::Show(bool aState) { mVisible = aState; }

void RikkaWidget::SetSizeMode(nsSizeMode aMode) {
  if (aMode == mSizeMode) {
    return;
  }
  if (aMode == nsSizeMode_Fullscreen) {
    MakeFullScreen(true);
    return;
  }
  if (mSizeMode == nsSizeMode_Fullscreen) {
    MakeFullScreen(false);
    return;
  }
  mSizeMode = aMode;
  if (mWidgetListener) {
    mWidgetListener->SizeModeChanged(mSizeMode);
  }
}

nsresult RikkaWidget::MakeFullScreen(bool aFullScreen) {
  if (Display* display = Display::Get()) {
    display->Send(PacketWriter::For(GeckoOp::FullscreenRequest)
                      .U32(mView)
                      .Flag(aFullScreen));
  }
  return NS_OK;
}

void RikkaWidget::SetFocus(Raise aRaise, dom::CallerType aCallerType) {
  if (aRaise != Raise::Yes) {
    return;
  }
  if (Display* display = Display::Get()) {
    display->Send(PacketWriter::For(GeckoOp::FocusRequest).U32(mView));
  }
}

void RikkaWidget::SetCursor(const Cursor& aCursor) {
  if (!mUpdateCursor && mCursor == aCursor) {
    return;
  }
  mUpdateCursor = false;
  mCursor = aCursor;
  SendCursor();
}

void RikkaWidget::SendCursor() {
  Display* display = Display::Get();
  if (!display) {
    return;
  }
  if (mCursor.IsCustom() && mCustomCursorAllowed) {
    const nsIntSize size = CustomCursorSize(mCursor);
    if (size.width > 0 && size.height > 0 && size.width <= kMaxCursorSize &&
        size.height <= kMaxCursorSize) {
      const gfx::IntSize raster(int32_t(std::ceil(size.width * mScale)),
                                int32_t(std::ceil(size.height * mScale)));
      RefPtr<gfx::SourceSurface> surface = mCursor.mContainer->GetFrameAtSize(
          raster, imgIContainer::FRAME_CURRENT,
          imgIContainer::FLAG_SYNC_DECODE | imgIContainer::FLAG_ASYNC_NOTIFY);
      RefPtr<gfx::DataSourceSurface> data =
          surface ? surface->GetDataSurface() : nullptr;
      if (UniqueFileHandle memory = PixelsToMemfd(data, "rikka-cursor")) {
        const gfx::IntSize actual = data->GetSize();
        const double scaleX = double(actual.width) / size.width;
        const double scaleY = double(actual.height) / size.height;
        display->Send(PacketWriter::For(GeckoOp::CursorImage)
                          .U32(mView)
                          .Img(Image{uint32_t(actual.width),
                                     uint32_t(actual.height),
                                     int32_t(mCursor.mHotspotX * scaleX),
                                     int32_t(mCursor.mHotspotY * scaleY)})
                          .Fd(memory.get()));
        mSentCursor.Truncate();
        return;
      }
    }
  }
  nsDependentCString name(CssCursor(mCursor.mDefaultCursor));
  if (mSentCursor.Equals(name)) {
    return;
  }
  mSentCursor = name;
  display->Send(PacketWriter::For(GeckoOp::Cursor).U32(mView).Str(name));
}

void RikkaWidget::LockNativePointer(NativePointerLockMode aMode) {
  mPointerLocked = true;
  if (Display* display = Display::Get()) {
    display->Send(
        PacketWriter::For(GeckoOp::PointerLock).U32(mView).Flag(true));
  }
}

void RikkaWidget::UnlockNativePointer() {
  mPointerLocked = false;
  if (Display* display = Display::Get()) {
    display->Send(
        PacketWriter::For(GeckoOp::PointerLock).U32(mView).Flag(false));
  }
}

void RikkaWidget::SetInputContext(const InputContext& aContext,
                                  const InputContextAction& aAction) {
  mInputContext = aContext;
  SendTextInputState();
}

widget::TextEventDispatcherListener*
RikkaWidget::GetNativeTextEventDispatcherListener() {
  return mTextInput;
}

void RikkaWidget::SendTextInputState() {
  Display* display = Display::Get();
  if (!display) {
    return;
  }
  PacketWriter packet = PacketWriter::For(GeckoOp::TextInputState);
  packet.U32(mView);
  if (mTextInput && mTextInput->IsFocused() &&
      mInputContext.mIMEState.IsEditable()) {
    packet.U8(1)
        .U8(uint8_t(PurposeOf(mInputContext)))
        .U32(HintsOf(mInputContext));
  } else {
    packet.U8(0);
  }
  display->Send(packet);
}

LayoutDeviceIntPoint RikkaWidget::ToDevice(float aX, float aY) const {
  return LayoutDeviceIntPoint(int32_t(std::round(aX * mScale)),
                              int32_t(std::round(aY * mScale)));
}

void RikkaWidget::Handle(EmbedderOp aOp, PacketReader& aPacket) {
  switch (aOp) {
    case EmbedderOp::Geometry: {
      uint32_t width;
      uint32_t height;
      double scale;
      if (aPacket.U32(&width) && aPacket.U32(&height) && aPacket.F64(&scale) &&
          aPacket.Finish() && width > 0 && height > 0 && scale > 0) {
        SetGeometry(width, height, scale);
      }
      return;
    }
    case EmbedderOp::Visibility: {
      bool visible;
      if (aPacket.Flag(&visible) && aPacket.Finish()) {
        SetHostVisible(visible);
      }
      return;
    }
    case EmbedderOp::Focus: {
      bool focused;
      if (aPacket.Flag(&focused) && aPacket.Finish()) {
        SetHostFocused(focused);
      }
      return;
    }
    case EmbedderOp::Fullscreen: {
      bool fullscreen;
      if (aPacket.Flag(&fullscreen) && aPacket.Finish()) {
        SetHostFullscreen(fullscreen);
      }
      return;
    }
    case EmbedderOp::PointerMotion:
      OnPointerMotion(aPacket);
      return;
    case EmbedderOp::PointerLeave:
      if (aPacket.Finish()) {
        OnPointerLeave();
      }
      return;
    case EmbedderOp::PointerButton:
      OnPointerButton(aPacket);
      return;
    case EmbedderOp::PointerRelative:
      OnPointerRelative(aPacket);
      return;
    case EmbedderOp::Scroll:
      OnScroll(aPacket);
      return;
    case EmbedderOp::Pinch:
      OnPinch(aPacket);
      return;
    case EmbedderOp::Hold:
      OnHold(aPacket);
      return;
    case EmbedderOp::Key:
      OnKey(aPacket);
      return;
    case EmbedderOp::Preedit:
      OnPreedit(aPacket);
      return;
    case EmbedderOp::Commit:
      OnCommit(aPacket);
      return;
    case EmbedderOp::DragEnter:
      OnDragEnter(aPacket);
      return;
    case EmbedderOp::DragMotion:
      OnDragMotion(aPacket);
      return;
    case EmbedderOp::DragLeave:
      if (aPacket.Finish()) {
        RefPtr<RikkaWidget> self = this;
        DragLeave(self);
      }
      return;
    case EmbedderOp::DragDrop:
      OnDrop(aPacket);
      return;
    default:
      NS_WARNING("Unexpected Rikka view packet");
      return;
  }
}

void RikkaWidget::SetGeometry(uint32_t aWidth, uint32_t aHeight,
                              double aScale) {
  RefPtr<RikkaWidget> kungFuDeathGrip = this;
  if (aScale != mScale) {
    mScale = aScale;
    NotifyAPZOfDPIChange();
    if (PresShell* presShell = GetPresShell()) {
      presShell->BackingScaleFactorChanged();
    }
    if (mCursor.IsCustom()) {
      mUpdateCursor = true;
      SendCursor();
    }
  }
  const LayoutDeviceIntSize size{int32_t(aWidth), int32_t(aHeight)};
  if (Display* display = Display::Get()) {
    display->ViewGeometry(mView, size, mScale);
  }
  if (size == mBounds.Size()) {
    return;
  }
  mBounds.SizeTo(size);
  if (mCompositorWidgetDelegate) {
    mCompositorWidgetDelegate->NotifyClientSizeChanged(size);
  }
  if (mWidgetListener) {
    mWidgetListener->WindowResized(this, size);
  }
  if (mAttachedWidgetListener) {
    mAttachedWidgetListener->WindowResized(this, size);
  }
}

void RikkaWidget::SetHostVisible(bool aVisible) {
  if (aVisible == mHostVisible) {
    return;
  }
  mHostVisible = aVisible;
  if (mVsyncSource) {
    mVsyncSource->SetHostVisible(aVisible);
  }
  if (mWidgetListener) {
    mWidgetListener->OcclusionStateChanged(!aVisible);
  }
}

void RikkaWidget::SetHostFocused(bool aFocused) {
  if (aFocused == mHostFocused) {
    return;
  }
  mHostFocused = aFocused;
  if (!mWidgetListener) {
    return;
  }
  if (aFocused) {
    mWidgetListener->WindowActivated();
  } else {
    mWidgetListener->WindowDeactivated();
  }
}

void RikkaWidget::SetHostFullscreen(bool aFullscreen) {
  const nsSizeMode mode =
      aFullscreen ? nsSizeMode_Fullscreen
                  : (mRestoreSizeMode == nsSizeMode_Fullscreen
                         ? nsSizeMode_Normal
                         : mRestoreSizeMode);
  if (mode == mSizeMode) {
    return;
  }
  if (aFullscreen) {
    mRestoreSizeMode = mSizeMode;
  }
  mSizeMode = mode;
  if (mWidgetListener) {
    mWidgetListener->SizeModeChanged(mSizeMode);
  }
}

void RikkaWidget::InitPointerEvent(WidgetMouseEvent& aEvent,
                                   const LayoutDeviceIntPoint& aPoint,
                                   uint8_t aModifiers) {
  aEvent.mRefPoint = aPoint;
  aEvent.mModifiers = ModifiersFromWire(aModifiers);
  aEvent.mButtons = mButtons;
  aEvent.mInputSource = dom::MouseEvent_Binding::MOZ_SOURCE_MOUSE;
  aEvent.AssignEventTime(WidgetEventTime());
}

void RikkaWidget::OnPointerMotion(PacketReader& aPacket) {
  float x;
  float y;
  uint8_t modifiers;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.U8(&modifiers) ||
      !aPacket.Finish()) {
    return;
  }
  mPointer = ToDevice(x, y);
  WidgetMouseEvent event(true, eMouseMove, this, WidgetMouseEvent::eReal);
  InitPointerEvent(event, mPointer, modifiers);
  DispatchInputEvent(&event);
}

void RikkaWidget::OnPointerLeave() {
  WidgetMouseEvent event(true, eMouseExitFromWidget, this,
                         WidgetMouseEvent::eReal);
  InitPointerEvent(event, mPointer, 0);
  event.mExitFrom = Some(WidgetMouseEvent::ePlatformTopLevel);
  DispatchInputEvent(&event);
}

uint32_t RikkaWidget::ClickCount(Button aButton,
                                 const LayoutDeviceIntPoint& aPoint) {
  const TimeStamp now = TimeStamp::Now();
  const double distance = std::hypot(double(aPoint.x - mLastClickPoint.x),
                                     double(aPoint.y - mLastClickPoint.y));
  const bool continued =
      mLastClickButton == Some(aButton) && !mLastClickTime.IsNull() &&
      (now - mLastClickTime).ToMilliseconds() < kDoubleClickMs &&
      distance <= kDoubleClickDistance * mScale;
  mClickCount = continued ? mClickCount % kMaxClicks + 1 : 1;
  mLastClickButton = Some(aButton);
  mLastClickPoint = aPoint;
  mLastClickTime = now;
  return mClickCount;
}

void RikkaWidget::OnPointerButton(PacketReader& aPacket) {
  float x;
  float y;
  Button button;
  bool pressed;
  uint8_t modifiers;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.Enum(&button, 3) ||
      !aPacket.Flag(&pressed) || !aPacket.U8(&modifiers) ||
      !aPacket.Finish()) {
    return;
  }
  RefPtr<RikkaWidget> kungFuDeathGrip = this;
  mPointer = ToDevice(x, y);
  if (pressed) {
    mButtons |= ButtonFlag(button);
  } else {
    mButtons &= ~ButtonFlag(button);
  }
  WidgetMouseEvent event(true, pressed ? eMouseDown : eMouseUp, this,
                         WidgetMouseEvent::eReal);
  InitPointerEvent(event, mPointer, modifiers);
  event.mButton = DomButton(button);
  event.mClickCount = pressed ? ClickCount(button, mPointer) : 1;
  const ContentAndAPZEventStatus status = DispatchInputEvent(&event);
  if (mDestroyed || button != Button::Secondary ||
      pressed == StaticPrefs::ui_context_menus_after_mouseup() ||
      status.mApzStatus == nsEventStatus_eConsumeNoDefault) {
    return;
  }
  WidgetPointerEvent contextMenu(true, eContextMenu, this);
  InitPointerEvent(contextMenu, mPointer, modifiers);
  contextMenu.mButton = MouseButton::eSecondary;
  contextMenu.mClickCount = event.mClickCount;
  DispatchInputEvent(&contextMenu);
}

void RikkaWidget::OnPointerRelative(PacketReader& aPacket) {
  float dx;
  float dy;
  if (!aPacket.F32(&dx) || !aPacket.F32(&dy) || !aPacket.Finish() ||
      !mPointerLocked) {
    return;
  }
  mRelativeRemainderX += dx * mScale;
  mRelativeRemainderY += dy * mScale;
  const int32_t movementX = int32_t(mRelativeRemainderX);
  const int32_t movementY = int32_t(mRelativeRemainderY);
  mRelativeRemainderX -= movementX;
  mRelativeRemainderY -= movementY;
  if (movementX == 0 && movementY == 0) {
    return;
  }
  WidgetMouseEvent event(true, eMouseMove, this, WidgetMouseEvent::eReal);
  InitPointerEvent(event, mPointer, 0);
  event.mMovement = Some(LayoutDeviceIntPoint(movementX, movementY));
  DispatchInputEvent(&event);
}

void RikkaWidget::OnScroll(PacketReader& aPacket) {
  float x;
  float y;
  float dx;
  float dy;
  ScrollSource source;
  uint8_t modifiers;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.F32(&dx) ||
      !aPacket.F32(&dy) || !aPacket.Enum(&source, 2) ||
      !aPacket.U8(&modifiers) || !aPacket.Finish()) {
    return;
  }
  mPointer = ToDevice(x, y);
  WidgetWheelEvent event(true, eWheel, this);
  event.mRefPoint = mPointer;
  event.mModifiers = ModifiersFromWire(modifiers);
  event.mButtons = mButtons;
  event.AssignEventTime(WidgetEventTime());
  event.mIsNoLineOrPageDelta = true;
  if (source == ScrollSource::Continuous) {
    event.mDeltaMode = dom::WheelEvent_Binding::DOM_DELTA_PIXEL;
    event.mDeltaX = dx * mScale;
    event.mDeltaY = dy * mScale;
  } else {
    const double notchesX = dx;
    const double notchesY = dy;
    event.mWheelTicksX = notchesX;
    event.mWheelTicksY = notchesY;
    if (StaticPrefs::general_smoothScroll_rikka_enabled()) {
      const double pixels =
          StaticPrefs::general_smoothScroll_rikka_notch() * mScale;
      event.mDeltaMode = dom::WheelEvent_Binding::DOM_DELTA_PIXEL;
      event.mDeltaX = notchesX * pixels;
      event.mDeltaY = notchesY * pixels;
    } else {
      event.mDeltaMode = dom::WheelEvent_Binding::DOM_DELTA_LINE;
      event.mDeltaX = notchesX * kLegacyLinesPerNotch;
      event.mDeltaY = notchesY * kLegacyLinesPerNotch;
    }
  }
  DispatchInputEvent(&event);
}

void RikkaWidget::OnPinch(PacketReader& aPacket) {
  float x;
  float y;
  Phase phase;
  float scale;
  uint8_t modifiers;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.Enum(&phase, 4) ||
      !aPacket.F32(&scale) || !aPacket.U8(&modifiers) || !aPacket.Finish() ||
      !StaticPrefs::apz_gtk_touchpad_pinch_enabled()) {
    return;
  }
  const ScreenPoint focus = ViewAs<ScreenPixel>(
      ToDevice(x, y),
      PixelCastJustification::LayoutDeviceIsScreenForUntransformedEvent);
  PinchGestureInput::PinchGestureType type =
      PinchGestureInput::PINCHGESTURE_END;
  ScreenCoord currentSpan(1.0f);
  ScreenCoord previousSpan(1.0f);
  switch (phase) {
    case Phase::Began:
      type = PinchGestureInput::PINCHGESTURE_START;
      currentSpan = scale;
      previousSpan = 0.999f;
      break;
    case Phase::Moved:
      if (scale == mLastPinchScale) {
        return;
      }
      type = PinchGestureInput::PINCHGESTURE_SCALE;
      currentSpan = scale;
      previousSpan = mLastPinchScale;
      break;
    case Phase::Ended:
    case Phase::Cancelled:
      type = PinchGestureInput::PINCHGESTURE_END;
      currentSpan = 1.0f;
      previousSpan = 1.0f;
      break;
  }
  PinchGestureInput event(type, PinchGestureInput::TRACKPAD, TimeStamp::Now(),
                          ExternalPoint(0, 0), focus, 100.0f * currentSpan,
                          100.0f * previousSpan, ModifiersFromWire(modifiers));
  if (!event.SetLineOrPageDeltaY(this)) {
    return;
  }
  mLastPinchScale = scale;
  DispatchPinchGestureInput(event);
}

void RikkaWidget::OnHold(PacketReader& aPacket) {
  Phase phase;
  if (!aPacket.Enum(&phase, 4) || !aPacket.Finish() ||
      !StaticPrefs::apz_gtk_touchpad_hold_enabled() || phase == Phase::Moved) {
    return;
  }
  const ScreenPoint point = ViewAs<ScreenPixel>(
      mPointer,
      PixelCastJustification::LayoutDeviceIsScreenForUntransformedEvent);
  PanGestureInput event(phase == Phase::Began
                            ? PanGestureInput::PANGESTURE_MAYSTART
                            : PanGestureInput::PANGESTURE_CANCELLED,
                        TimeStamp::Now(), point, ScreenPoint(), 0);
  DispatchPanGestureInput(event);
}

void RikkaWidget::OnKey(PacketReader& aPacket) {
  bool pressed;
  uint32_t code;
  nsCString key;
  uint8_t modifiers;
  if (!aPacket.Flag(&pressed) || !aPacket.U32(&code) || !aPacket.Str(&key) ||
      !aPacket.U8(&modifiers) || !aPacket.Finish() || !mTextInput) {
    return;
  }
  const bool repeat = pressed && mPressedKeys.Contains(code);
  if (pressed) {
    mPressedKeys.Insert(code);
  } else {
    mPressedKeys.Remove(code);
  }
  if (pressed && key.EqualsLiteral("Escape") && CancelOutgoingDrag()) {
    return;
  }
  RefPtr<RikkaTextInput> textInput = mTextInput;
  textInput->DispatchKey(pressed, code, key, modifiers, repeat);
}

void RikkaWidget::OnPreedit(PacketReader& aPacket) {
  nsCString text;
  uint8_t hasCursor;
  if (!aPacket.Str(&text) || !aPacket.U8(&hasCursor) || hasCursor > 1) {
    return;
  }
  Maybe<PreeditCursor> cursor;
  if (hasCursor) {
    PreeditCursor span;
    if (!aPacket.U32(&span.mStart) || !aPacket.U32(&span.mEnd)) {
      return;
    }
    cursor = Some(span);
  }
  if (!aPacket.Finish() || !mTextInput) {
    return;
  }
  RefPtr<RikkaTextInput> textInput = mTextInput;
  textInput->Preedit(text, cursor);
}

void RikkaWidget::OnCommit(PacketReader& aPacket) {
  nsCString text;
  if (!aPacket.Str(&text) || !aPacket.Finish() || !mTextInput) {
    return;
  }
  RefPtr<RikkaTextInput> textInput = mTextInput;
  textInput->Commit(text);
}

void RikkaWidget::OnDragEnter(PacketReader& aPacket) {
  uint32_t serial;
  float x;
  float y;
  nsTArray<nsCString> mimes;
  uint8_t actions;
  bool own;
  if (!aPacket.U32(&serial) || !aPacket.F32(&x) || !aPacket.F32(&y) ||
      !aPacket.Strs(&mimes) || !aPacket.U8(&actions) || !aPacket.Flag(&own) ||
      !aPacket.Finish()) {
    return;
  }
  RefPtr<RikkaWidget> self = this;
  DragEnter(self, serial, ToDevice(x, y), std::move(mimes), actions, own, 0);
}

void RikkaWidget::OnDragMotion(PacketReader& aPacket) {
  float x;
  float y;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.Finish()) {
    return;
  }
  RefPtr<RikkaWidget> self = this;
  DragMotion(self, ToDevice(x, y), 0);
}

void RikkaWidget::OnDrop(PacketReader& aPacket) {
  float x;
  float y;
  if (!aPacket.F32(&x) || !aPacket.F32(&y) || !aPacket.Finish()) {
    return;
  }
  RefPtr<RikkaWidget> self = this;
  DragDrop(self, ToDevice(x, y), 0);
}

}  // namespace mozilla::rikka

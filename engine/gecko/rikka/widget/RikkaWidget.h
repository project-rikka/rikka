/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaWidget_h
#define mozilla_rikka_RikkaWidget_h

#include "Embedding.h"
#include "Wire.h"
#include "mozilla/TimeStamp.h"
#include "mozilla/widget/IMEData.h"
#include "nsIWidget.h"
#include "nsTHashSet.h"

namespace mozilla {
class VsyncDispatcher;
}

namespace mozilla::rikka {

class RikkaTextInput;
class RikkaVsyncSource;

class RikkaWidget final : public nsIWidget {
 public:
  explicit RikkaWidget(const ViewOpening& aOpening);

  NS_INLINE_DECL_REFCOUNTING_INHERITED(RikkaWidget, nsIWidget)

  static RikkaWidget* FromWidget(nsIWidget* aWidget);

  uint32_t View() const { return mView; }
  double Scale() const { return mScale; }

  void Handle(EmbedderOp aOp, PacketReader& aPacket);

  void* GetNativeData(uint32_t aDataType) override { return nullptr; }

  nsresult Create(nsIWidget* aParent, const LayoutDeviceIntRect& aRect,
                  const widget::InitData& aInitData) override;
  using nsIWidget::Create;

  void GetCompositorWidgetInitData(
      widget::CompositorWidgetInitData* aInitData) override;
  void SetCompositorWidgetDelegate(
      widget::CompositorWidgetDelegate* aDelegate) override;
  void CreateCompositorVsyncDispatcher() override;
  RefPtr<VsyncDispatcher> GetVsyncDispatcher() override;
  bool WidgetTypeSupportsNativeCompositing() override { return false; }

  void Destroy() override;
  void Show(bool aState) override;
  bool IsVisible() const override { return mVisible; }
  void Move(const DesktopPoint&) override {}
  void Resize(const DesktopSize&, bool aRepaint) override {}
  void Resize(const DesktopRect&, bool aRepaint) override {}
  nsSizeMode SizeMode() override { return mSizeMode; }
  void SetSizeMode(nsSizeMode aMode) override;
  nsresult MakeFullScreen(bool aFullScreen) override;
  void Enable(bool aState) override { mEnabled = aState; }
  bool IsEnabled() const override { return mEnabled; }
  void SetFocus(Raise aRaise, dom::CallerType aCallerType) override;
  LayoutDeviceIntRect GetBounds() override { return mBounds; }
  void Invalidate(const LayoutDeviceIntRect& aRect) override {}
  nsresult SetTitle(const nsAString& aTitle) override { return NS_OK; }
  LayoutDeviceIntPoint WidgetToScreenOffset() override {
    return LayoutDeviceIntPoint();
  }
  DesktopToLayoutDeviceScale GetDesktopToDeviceScale() const override {
    return DesktopToLayoutDeviceScale(float(mScale));
  }
  double GetDefaultScaleInternal() override { return mScale; }

  void SetCursor(const Cursor& aCursor) override;
  void LockNativePointer(NativePointerLockMode aMode) override;
  void UnlockNativePointer() override;

  void SetInputContext(const InputContext& aContext,
                       const InputContextAction& aAction) override;
  InputContext GetInputContext() override { return mInputContext; }
  TextEventDispatcherListener* GetNativeTextEventDispatcherListener() override;

  void SendTextInputState();

 private:
  ~RikkaWidget() override;

  LayoutDeviceIntPoint ToDevice(float aX, float aY) const;
  void SetGeometry(uint32_t aWidth, uint32_t aHeight, double aScale);
  void SetHostVisible(bool aVisible);
  void SetHostFocused(bool aFocused);
  void SetHostFullscreen(bool aFullscreen);
  void OnPointerMotion(PacketReader& aPacket);
  void OnPointerLeave();
  void OnPointerButton(PacketReader& aPacket);
  void OnPointerRelative(PacketReader& aPacket);
  void OnScroll(PacketReader& aPacket);
  void OnPinch(PacketReader& aPacket);
  void OnHold(PacketReader& aPacket);
  void OnKey(PacketReader& aPacket);
  void OnPreedit(PacketReader& aPacket);
  void OnCommit(PacketReader& aPacket);
  void OnDragEnter(PacketReader& aPacket);
  void OnDragMotion(PacketReader& aPacket);
  void OnDrop(PacketReader& aPacket);
  void InitPointerEvent(WidgetMouseEvent& aEvent,
                        const LayoutDeviceIntPoint& aPoint,
                        uint8_t aModifiers);
  uint32_t ClickCount(Button aButton, const LayoutDeviceIntPoint& aPoint);
  void SendCursor();

  const uint32_t mView;
  double mScale;
  LayoutDeviceIntRect mBounds;
  bool mVisible = false;
  bool mHostVisible = true;
  bool mHostFocused = false;
  bool mEnabled = true;
  bool mDestroyed = false;
  bool mPointerLocked = false;
  nsSizeMode mSizeMode = nsSizeMode_Normal;
  nsSizeMode mRestoreSizeMode = nsSizeMode_Normal;
  InputContext mInputContext;
  widget::CompositorWidgetDelegate* mCompositorWidgetDelegate = nullptr;
  RefPtr<RikkaVsyncSource> mVsyncSource;
  RefPtr<VsyncDispatcher> mVsyncDispatcher;
  RefPtr<RikkaTextInput> mTextInput;
  LayoutDeviceIntPoint mPointer;
  int16_t mButtons = 0;
  Maybe<Button> mLastClickButton;
  LayoutDeviceIntPoint mLastClickPoint;
  TimeStamp mLastClickTime;
  uint32_t mClickCount = 0;
  float mLastPinchScale = 1.0f;
  float mRelativeRemainderX = 0.0f;
  float mRelativeRemainderY = 0.0f;
  nsTHashSet<uint32_t> mPressedKeys;
  nsCString mSentCursor;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaWidget_h

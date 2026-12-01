/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaCompositorWidget_h
#define mozilla_rikka_RikkaCompositorWidget_h

#include "mozilla/DataMutex.h"
#include "mozilla/Maybe.h"
#include "mozilla/UniquePtrExtensions.h"
#include "mozilla/widget/CompositorWidget.h"

namespace mozilla::widget {
class RikkaCompositorWidgetInitData;
}

namespace mozilla::rikka {

class RikkaSurface;

class RikkaCompositorWidget : public widget::CompositorWidget,
                              public widget::CompositorWidgetDelegate {
 public:
  RikkaCompositorWidget(const widget::RikkaCompositorWidgetInitData& aInitData,
                        const layers::CompositorOptions& aOptions,
                        nsIWidget* aWidget);

  uintptr_t GetWidgetKey() override;
  LayoutDeviceIntSize GetClientSize() override;
  nsIWidget* RealWidget() override { return mWidget; }
  widget::CompositorWidgetDelegate* AsDelegate() override { return this; }
  RikkaCompositorWidget* AsRikka() override { return this; }
  void ObserveVsync(VsyncObserver* aObserver) override;

  already_AddRefed<gfx::DrawTarget> StartRemoteDrawingInRegion(
      const LayoutDeviceIntRegion& aInvalidRegion) override;
  void EndRemoteDrawingInRegion(
      gfx::DrawTarget* aDrawTarget,
      const LayoutDeviceIntRegion& aInvalidRegion) override;

  void NotifyClientSizeChanged(const LayoutDeviceIntSize& aClientSize) override;

  RikkaSurface* Surface() const { return mSurface; }

 protected:
  ~RikkaCompositorWidget() override;

 private:
  struct SharedPixels {
    uint32_t mId = 0;
    UniqueFileHandle mMemory;
    void* mMapping = nullptr;
    size_t mLength = 0;
    gfx::IntSize mSize;
    int32_t mStride = 0;
  };

  bool EnsurePixels(const gfx::IntSize& aSize);
  void ReleasePixels();

  nsIWidget* const mWidget;
  RefPtr<RikkaSurface> mSurface;
  DataMutex<LayoutDeviceIntSize> mClientSize;
  Maybe<SharedPixels> mPixels;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaCompositorWidget_h

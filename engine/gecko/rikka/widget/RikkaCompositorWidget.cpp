/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaCompositorWidget.h"

#include <sys/mman.h>
#include <unistd.h>

#include "RikkaSurface.h"
#include "VsyncDispatcher.h"
#include "mozilla/gfx/2D.h"
#include "mozilla/widget/PlatformWidgetTypes.h"
#include "nsIWidget.h"

namespace mozilla::rikka {

static constexpr double kReleasePatienceMs = 1000.0;
static constexpr int32_t kBytesPerPixel = 4;

RikkaCompositorWidget::RikkaCompositorWidget(
    const widget::RikkaCompositorWidgetInitData& aInitData,
    const layers::CompositorOptions& aOptions, nsIWidget* aWidget)
    : CompositorWidget(aOptions),
      mWidget(aWidget),
      mSurface(RikkaSurface::Open(aInitData.Surface().ClonePlatformHandle())),
      mClientSize(LayoutDeviceIntSize(aInitData.InitialClientSize()),
                  "rikka::RikkaCompositorWidget::mClientSize") {}

RikkaCompositorWidget::~RikkaCompositorWidget() {
  ReleasePixels();
  if (mSurface) {
    mSurface->Shutdown();
  }
}

uintptr_t RikkaCompositorWidget::GetWidgetKey() {
  return reinterpret_cast<uintptr_t>(this);
}

LayoutDeviceIntSize RikkaCompositorWidget::GetClientSize() {
  auto size = mClientSize.Lock();
  return *size;
}

void RikkaCompositorWidget::NotifyClientSizeChanged(
    const LayoutDeviceIntSize& aClientSize) {
  auto size = mClientSize.Lock();
  *size = aClientSize;
}

void RikkaCompositorWidget::ObserveVsync(VsyncObserver* aObserver) {
  if (!mWidget) {
    return;
  }
  if (RefPtr<CompositorVsyncDispatcher> dispatcher =
          mWidget->GetCompositorVsyncDispatcher()) {
    dispatcher->SetCompositorVsyncObserver(aObserver);
  }
}

bool RikkaCompositorWidget::EnsurePixels(const gfx::IntSize& aSize) {
  if (mPixels && mPixels->mSize == aSize) {
    return true;
  }
  ReleasePixels();
  if (!mSurface || aSize.width <= 0 || aSize.height <= 0) {
    return false;
  }
  SharedPixels pixels;
  pixels.mSize = aSize;
  pixels.mStride = aSize.width * kBytesPerPixel;
  pixels.mLength = size_t(pixels.mStride) * size_t(aSize.height);
  pixels.mMemory =
      UniqueFileHandle(memfd_create("rikka-surface", MFD_CLOEXEC));
  if (!pixels.mMemory ||
      ftruncate(pixels.mMemory.get(), off_t(pixels.mLength)) != 0) {
    return false;
  }
  pixels.mMapping = mmap(nullptr, pixels.mLength, PROT_READ | PROT_WRITE,
                         MAP_SHARED, pixels.mMemory.get(), 0);
  if (pixels.mMapping == MAP_FAILED) {
    return false;
  }
  pixels.mId = mSurface->NewBufferId();
  if (!mSurface->AddShm(pixels.mId, uint32_t(aSize.width),
                        uint32_t(aSize.height), uint32_t(pixels.mStride),
                        pixels.mMemory.get())) {
    munmap(pixels.mMapping, pixels.mLength);
    return false;
  }
  mPixels = Some(std::move(pixels));
  return true;
}

void RikkaCompositorWidget::ReleasePixels() {
  if (!mPixels) {
    return;
  }
  if (mSurface) {
    mSurface->Destroy(mPixels->mId);
  }
  munmap(mPixels->mMapping, mPixels->mLength);
  mPixels.reset();
}

already_AddRefed<gfx::DrawTarget>
RikkaCompositorWidget::StartRemoteDrawingInRegion(
    const LayoutDeviceIntRegion& aInvalidRegion) {
  const LayoutDeviceIntSize client = GetClientSize();
  if (!EnsurePixels(gfx::IntSize(client.width, client.height))) {
    return nullptr;
  }
  if (!mSurface->WaitForRelease(
          mPixels->mId, TimeDuration::FromMilliseconds(kReleasePatienceMs))) {
    return nullptr;
  }
  return gfx::Factory::CreateDrawTargetForData(
      gfx::BackendType::SKIA, static_cast<uint8_t*>(mPixels->mMapping),
      mPixels->mSize, mPixels->mStride, gfx::SurfaceFormat::B8G8R8A8);
}

void RikkaCompositorWidget::EndRemoteDrawingInRegion(
    gfx::DrawTarget* aDrawTarget, const LayoutDeviceIntRegion& aInvalidRegion) {
  if (!mPixels || !mSurface) {
    return;
  }
  nsTArray<DeviceRect> damage;
  for (auto iter = aInvalidRegion.RectIter(); !iter.Done(); iter.Next()) {
    const LayoutDeviceIntRect& rect = iter.Get();
    damage.AppendElement(DeviceRect{rect.x, rect.y, rect.width, rect.height});
  }
  mSurface->Present(mPixels->mId, damage, -1);
}

}  // namespace mozilla::rikka

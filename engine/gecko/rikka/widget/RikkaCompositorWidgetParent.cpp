/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaCompositorWidgetParent.h"

#include "VsyncDispatcher.h"
#include "mozilla/widget/PlatformWidgetTypes.h"
#include "nsXULAppAPI.h"

namespace mozilla::rikka {

RikkaCompositorWidgetParent::RikkaCompositorWidgetParent(
    const widget::RikkaCompositorWidgetInitData& aInitData,
    const layers::CompositorOptions& aOptions)
    : RikkaCompositorWidget(aInitData, aOptions, nullptr) {
  MOZ_ASSERT(XRE_IsGPUProcess());
}

void RikkaCompositorWidgetParent::ObserveVsync(VsyncObserver* aObserver) {
  if (aObserver) {
    (void)SendObserveVsync();
  } else {
    (void)SendUnobserveVsync();
  }
  mVsyncObserver = aObserver;
}

RefPtr<VsyncObserver> RikkaCompositorWidgetParent::GetVsyncObserver() const {
  return mVsyncObserver;
}

mozilla::ipc::IPCResult
RikkaCompositorWidgetParent::RecvNotifyClientSizeChanged(
    const LayoutDeviceIntSize& aClientSize) {
  NotifyClientSizeChanged(aClientSize);
  return IPC_OK();
}

}  // namespace mozilla::rikka

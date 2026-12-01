/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaCompositorWidgetParent_h
#define mozilla_rikka_RikkaCompositorWidgetParent_h

#include "RikkaCompositorWidget.h"
#include "mozilla/widget/PCompositorWidgetParent.h"

namespace mozilla::rikka {

class RikkaCompositorWidgetParent final
    : public widget::PCompositorWidgetParent,
      public RikkaCompositorWidget {
 public:
  NS_INLINE_DECL_REFCOUNTING_INHERITED(RikkaCompositorWidgetParent,
                                       widget::CompositorWidget)

  RikkaCompositorWidgetParent(
      const widget::RikkaCompositorWidgetInitData& aInitData,
      const layers::CompositorOptions& aOptions);

  void ActorDestroy(ActorDestroyReason aWhy) override {}
  void ObserveVsync(VsyncObserver* aObserver) override;
  RefPtr<VsyncObserver> GetVsyncObserver() const override;

  mozilla::ipc::IPCResult RecvNotifyClientSizeChanged(
      const LayoutDeviceIntSize& aClientSize) override;
  mozilla::ipc::IPCResult RecvCleanupResources() override { return IPC_OK(); }

 private:
  ~RikkaCompositorWidgetParent() override = default;

  RefPtr<VsyncObserver> mVsyncObserver;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaCompositorWidgetParent_h

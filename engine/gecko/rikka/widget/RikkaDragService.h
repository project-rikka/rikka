/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaDragService_h
#define mozilla_rikka_RikkaDragService_h

#include "Units.h"
#include "Wire.h"
#include "mozilla/EventForwards.h"
#include "mozilla/Maybe.h"
#include "nsBaseDragService.h"
#include "nsTHashMap.h"

class nsIArray;

namespace mozilla::rikka {

class RikkaWidget;

class RikkaDragSession final : public nsBaseDragSession {
 public:
  NS_DECL_ISUPPORTS_INHERITED

  NS_IMETHOD GetData(nsITransferable* aTransferable, uint32_t aItem) override;
  NS_IMETHOD GetNumDropItems(uint32_t* aNumItems) override;
  NS_IMETHOD IsDataFlavorSupported(const char* aDataFlavor,
                                   bool* aSupported) override;
  bool MustUpdateDataTransfer(EventMessage aMessage) override;

  MOZ_CAN_RUN_SCRIPT nsresult EndDragSessionImpl(bool aDoneDrag,
                                                 uint32_t aKeyModifiers) override;

  void SetForeign(uint32_t aSerial, nsTArray<nsCString>&& aMimes);
  Maybe<uint32_t> OutgoingSerial() const { return mOutgoingSerial; }
  void Serve(const nsACString& aMime, UniqueFileHandle aFd);

 protected:
  ~RikkaDragSession() override = default;

  MOZ_CAN_RUN_SCRIPT nsresult InvokeDragSessionImpl(
      nsIWidget* aWidget, nsIArray* aTransferables,
      const Maybe<CSSIntRegion>& aRegion, uint32_t aActionType) override;

 private:
  nsITransferable* SourceTransferable(uint32_t aItem) const;
  const nsTArray<uint8_t>* Fetch(const nsACString& aMime);
  void Start(RikkaWidget* aWidget, nsITransferable* aSource, uint32_t aSerial,
             const Maybe<CSSIntRegion>& aRegion, uint8_t aActions);

  nsCOMPtr<nsIArray> mSourceTransferables;
  Maybe<uint32_t> mOutgoingSerial;
  uint32_t mForeignSerial = 0;
  nsTArray<nsCString> mForeignMimes;
  nsTHashMap<nsCStringHashKey, nsTArray<uint8_t>> mFetched;
};

class RikkaDragService final : public nsBaseDragService {
 public:
  static already_AddRefed<RikkaDragService> GetInstance();

 protected:
  already_AddRefed<nsIDragSession> CreateDragSession() override;
};

MOZ_CAN_RUN_SCRIPT_BOUNDARY void DragEnter(
    RikkaWidget* aWidget, uint32_t aSerial, const LayoutDeviceIntPoint& aPoint,
    nsTArray<nsCString>&& aMimes, uint8_t aActions, bool aOwn,
    Modifiers aModifiers);
MOZ_CAN_RUN_SCRIPT_BOUNDARY void DragMotion(RikkaWidget* aWidget,
                                            const LayoutDeviceIntPoint& aPoint,
                                            Modifiers aModifiers);
MOZ_CAN_RUN_SCRIPT_BOUNDARY void DragLeave(RikkaWidget* aWidget);
MOZ_CAN_RUN_SCRIPT_BOUNDARY void DragDrop(RikkaWidget* aWidget,
                                          const LayoutDeviceIntPoint& aPoint,
                                          Modifiers aModifiers);
MOZ_CAN_RUN_SCRIPT_BOUNDARY bool CancelOutgoingDrag();

void HandleDragSend(PacketReader& aPacket);
MOZ_CAN_RUN_SCRIPT_BOUNDARY void HandleDragEnded(PacketReader& aPacket);

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaDragService_h

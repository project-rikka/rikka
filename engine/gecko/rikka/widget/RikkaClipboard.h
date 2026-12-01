/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaClipboard_h
#define mozilla_rikka_RikkaClipboard_h

#include "Wire.h"
#include "mozilla/Maybe.h"
#include "nsBaseClipboard.h"
#include "nsCOMPtr.h"
#include "nsITransferable.h"

namespace mozilla::rikka {

class RikkaClipboard final : public nsBaseClipboard {
 public:
  RikkaClipboard();

  NS_DECL_ISUPPORTS_INHERITED

  static RikkaClipboard* Get();

  void HostChanged(SelectionKind aKind, nsTArray<nsCString>&& aMimes);
  void Serve(SelectionKind aKind, uint32_t aSerial, const nsACString& aMime,
             UniqueFileHandle aFd);

  mozilla::Result<int32_t, nsresult> GetNativeClipboardSequenceNumber(
      ClipboardType aWhichClipboard) override;

 protected:
  ~RikkaClipboard() override;

  NS_IMETHOD SetNativeClipboardData(nsITransferable* aTransferable,
                                    ClipboardType aWhichClipboard) override;
  mozilla::Result<nsCOMPtr<nsISupports>, nsresult> GetNativeClipboardData(
      const nsACString& aFlavor, ClipboardType aWhichClipboard,
      uint64_t aThreshold) override;
  void AsyncGetNativeClipboardData(const nsACString& aFlavor,
                                   ClipboardType aWhichClipboard,
                                   GetNativeDataCallback&& aCallback) override;
  nsresult EmptyNativeClipboardData(ClipboardType aWhichClipboard) override;
  mozilla::Result<bool, nsresult> HasNativeClipboardDataMatchingFlavors(
      const nsTArray<nsCString>& aFlavorList,
      ClipboardType aWhichClipboard) override;

 private:
  struct Slot {
    nsTArray<nsCString> mHostMimes;
    nsCOMPtr<nsITransferable> mOwned;
    Maybe<uint32_t> mOwnedSerial;
    int32_t mSequence = 0;
  };

  Slot* SlotFor(ClipboardType aWhichClipboard);
  Slot& SlotFor(SelectionKind aKind);
  bool Request(SelectionKind aKind, const nsACString& aMime,
               UniqueFileHandle* aRead);

  Slot mClipboard;
  Slot mPrimary;
  uint32_t mNextSerial = 1;
};

void HandleSelection(PacketReader& aPacket);
void HandleSelectionSend(PacketReader& aPacket);

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaClipboard_h

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaClipboard.h"

#include "Embedding.h"
#include "RikkaTransfer.h"
#include "nsIClipboard.h"
#include "nsServiceManagerUtils.h"
#include "nsThreadUtils.h"

namespace mozilla::rikka {

namespace {

constexpr double kPastePatienceSeconds = 3.0;
RikkaClipboard* sInstance = nullptr;

TimeDuration PastePatience() {
  return TimeDuration::FromSeconds(kPastePatienceSeconds);
}

}  // namespace

NS_IMPL_ISUPPORTS_INHERITED0(RikkaClipboard, nsBaseClipboard)

RikkaClipboard::RikkaClipboard()
    : nsBaseClipboard(dom::ClipboardCapabilities(
          true /* supportsSelectionClipboard */,
          false /* supportsFindClipboard */,
          true /* supportsSelectionCache */)) {
  MOZ_ASSERT(NS_IsMainThread());
  sInstance = this;
}

RikkaClipboard::~RikkaClipboard() {
  if (sInstance == this) {
    sInstance = nullptr;
  }
}

RikkaClipboard* RikkaClipboard::Get() {
  MOZ_ASSERT(NS_IsMainThread());
  if (!sInstance) {
    nsCOMPtr<nsIClipboard> service =
        do_GetService("@mozilla.org/widget/parent/clipboard;1");
  }
  return sInstance;
}

RikkaClipboard::Slot* RikkaClipboard::SlotFor(ClipboardType aWhichClipboard) {
  switch (aWhichClipboard) {
    case nsIClipboard::kGlobalClipboard:
      return &mClipboard;
    case nsIClipboard::kSelectionClipboard:
      return &mPrimary;
    default:
      return nullptr;
  }
}

RikkaClipboard::Slot& RikkaClipboard::SlotFor(SelectionKind aKind) {
  return aKind == SelectionKind::Primary ? mPrimary : mClipboard;
}

static SelectionKind KindFor(int32_t aWhichClipboard) {
  return aWhichClipboard == nsIClipboard::kSelectionClipboard
             ? SelectionKind::Primary
             : SelectionKind::Clipboard;
}

void RikkaClipboard::HostChanged(SelectionKind aKind,
                                 nsTArray<nsCString>&& aMimes) {
  Slot& slot = SlotFor(aKind);
  slot.mHostMimes = std::move(aMimes);
  slot.mOwned = nullptr;
  slot.mOwnedSerial.reset();
  slot.mSequence++;
}

void RikkaClipboard::Serve(SelectionKind aKind, uint32_t aSerial,
                           const nsACString& aMime, UniqueFileHandle aFd) {
  Slot& slot = SlotFor(aKind);
  if (slot.mOwnedSerial != Some(aSerial) || !slot.mOwned) {
    return;
  }
  nsTArray<uint8_t> data;
  if (!ExportData(slot.mOwned, aMime, data)) {
    return;
  }
  WriteAllInBackground(std::move(aFd), std::move(data));
}

mozilla::Result<int32_t, nsresult>
RikkaClipboard::GetNativeClipboardSequenceNumber(
    ClipboardType aWhichClipboard) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    return Err(NS_ERROR_NOT_AVAILABLE);
  }
  return slot->mSequence;
}

NS_IMETHODIMP
RikkaClipboard::SetNativeClipboardData(nsITransferable* aTransferable,
                                       ClipboardType aWhichClipboard) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    return NS_ERROR_NOT_AVAILABLE;
  }
  uint32_t serial = mNextSerial++;
  slot->mOwned = aTransferable;
  slot->mOwnedSerial = Some(serial);
  slot->mHostMimes.Clear();
  ExportedMimes(aTransferable, slot->mHostMimes);
  slot->mSequence++;
  if (Display* display = Display::Get()) {
    display->Send(PacketWriter::For(GeckoOp::SelectionOffer)
                      .U8(uint8_t(KindFor(aWhichClipboard)))
                      .U32(serial)
                      .Strs(slot->mHostMimes));
  }
  return NS_OK;
}

bool RikkaClipboard::Request(SelectionKind aKind, const nsACString& aMime,
                             UniqueFileHandle* aRead) {
  Display* display = Display::Get();
  UniqueFileHandle write;
  if (!display || !MakePipe(aRead, &write)) {
    return false;
  }
  display->Send(PacketWriter::For(GeckoOp::SelectionRead)
                    .U8(uint8_t(aKind))
                    .Str(aMime)
                    .Fd(write.get()));
  return true;
}

mozilla::Result<nsCOMPtr<nsISupports>, nsresult>
RikkaClipboard::GetNativeClipboardData(const nsACString& aFlavor,
                                       ClipboardType aWhichClipboard,
                                       uint64_t aThreshold) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    return Err(NS_ERROR_NOT_AVAILABLE);
  }
  if (slot->mOwned) {
    nsCOMPtr<nsISupports> data;
    slot->mOwned->GetTransferData(PromiseFlatCString(aFlavor).get(),
                                  getter_AddRefs(data));
    return data;
  }
  nsAutoCString mime;
  UniqueFileHandle read;
  if (!PickMime(slot->mHostMimes, aFlavor, mime) ||
      !Request(KindFor(aWhichClipboard), mime, &read)) {
    return nsCOMPtr<nsISupports>{};
  }
  nsTArray<uint8_t> bytes;
  if (!ReadAll(read.get(), PastePatience(), bytes)) {
    return nsCOMPtr<nsISupports>{};
  }
  if (aThreshold && bytes.Length() > aThreshold) {
    return Err(NS_ERROR_CLIPBOARD_TOO_BIG);
  }
  return nsCOMPtr<nsISupports>(ImportData(aFlavor, mime, bytes, 0));
}

void RikkaClipboard::AsyncGetNativeClipboardData(
    const nsACString& aFlavor, ClipboardType aWhichClipboard,
    GetNativeDataCallback&& aCallback) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    aCallback(Err(NS_ERROR_NOT_AVAILABLE));
    return;
  }
  if (slot->mOwned) {
    aCallback(GetNativeClipboardData(aFlavor, aWhichClipboard, 0));
    return;
  }
  nsAutoCString mime;
  UniqueFileHandle read;
  if (!PickMime(slot->mHostMimes, aFlavor, mime) ||
      !Request(KindFor(aWhichClipboard), mime, &read)) {
    aCallback(nsCOMPtr<nsISupports>{});
    return;
  }
  nsCString flavor(aFlavor);
  nsCOMPtr<nsISerialEventTarget> main = GetMainThreadSerialEventTarget();
  NS_DispatchBackgroundTask(
      NS_NewRunnableFunction(
          "rikka::RikkaClipboard::AsyncGetNativeClipboardData",
          [read = std::move(read), flavor = std::move(flavor),
           mime = nsCString(mime), main = std::move(main),
           callback = std::move(aCallback)]() mutable {
            nsTArray<uint8_t> bytes;
            bool complete = ReadAll(read.get(), PastePatience(), bytes);
            main->Dispatch(NS_NewRunnableFunction(
                "rikka::RikkaClipboard::Pasted",
                [complete, bytes = std::move(bytes), flavor = std::move(flavor),
                 mime = std::move(mime),
                 callback = std::move(callback)]() mutable {
                  if (!complete) {
                    callback(nsCOMPtr<nsISupports>{});
                    return;
                  }
                  callback(
                      nsCOMPtr<nsISupports>(ImportData(flavor, mime, bytes, 0)));
                }));
          }),
      NS_DISPATCH_EVENT_MAY_BLOCK);
}

nsresult RikkaClipboard::EmptyNativeClipboardData(
    ClipboardType aWhichClipboard) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    return NS_ERROR_NOT_AVAILABLE;
  }
  if (slot->mOwnedSerial) {
    if (Display* display = Display::Get()) {
      display->Send(PacketWriter::For(GeckoOp::SelectionWithdraw)
                        .U8(uint8_t(KindFor(aWhichClipboard)))
                        .U32(*slot->mOwnedSerial));
    }
  }
  slot->mOwned = nullptr;
  slot->mOwnedSerial.reset();
  slot->mHostMimes.Clear();
  slot->mSequence++;
  return NS_OK;
}

mozilla::Result<bool, nsresult>
RikkaClipboard::HasNativeClipboardDataMatchingFlavors(
    const nsTArray<nsCString>& aFlavorList, ClipboardType aWhichClipboard) {
  Slot* slot = SlotFor(aWhichClipboard);
  if (!slot) {
    return Err(NS_ERROR_NOT_AVAILABLE);
  }
  for (const nsCString& flavor : aFlavorList) {
    nsAutoCString mime;
    if (PickMime(slot->mHostMimes, flavor, mime)) {
      return true;
    }
  }
  return false;
}

void HandleSelection(PacketReader& aPacket) {
  SelectionKind kind;
  nsTArray<nsCString> mimes;
  if (!aPacket.Enum(&kind, 2) || !aPacket.Strs(&mimes) || !aPacket.Finish()) {
    NS_WARNING("Malformed Rikka selection packet");
    return;
  }
  if (RikkaClipboard* clipboard = RikkaClipboard::Get()) {
    clipboard->HostChanged(kind, std::move(mimes));
  }
}

void HandleSelectionSend(PacketReader& aPacket) {
  SelectionKind kind;
  uint32_t serial;
  nsCString mime;
  UniqueFileHandle fd;
  if (!aPacket.Enum(&kind, 2) || !aPacket.U32(&serial) ||
      !aPacket.Str(&mime) || !aPacket.Fd(&fd) || !aPacket.Finish()) {
    NS_WARNING("Malformed Rikka selection request");
    return;
  }
  if (RikkaClipboard* clipboard = RikkaClipboard::Get()) {
    clipboard->Serve(kind, serial, mime, std::move(fd));
  }
}

}  // namespace mozilla::rikka

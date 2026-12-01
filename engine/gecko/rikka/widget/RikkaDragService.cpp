/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaDragService.h"

#include "Embedding.h"
#include "RikkaTransfer.h"
#include "RikkaWidget.h"
#include "mozilla/ClearOnShutdown.h"
#include "mozilla/MouseEvents.h"
#include "mozilla/StaticPtr.h"
#include "mozilla/gfx/2D.h"
#include "nsArrayUtils.h"
#include "nsIArray.h"
#include "nsITransferable.h"
#include "nsPresContext.h"

namespace mozilla::rikka {

namespace {

constexpr double kDropPatienceSeconds = 3.0;

StaticRefPtr<RikkaDragService> sService;
uint32_t sNextSerial = 1;

uint32_t DragActionFor(uint8_t aActions, bool aOwn) {
  const bool copy = aActions & kDragCopy;
  const bool move = aActions & kDragMove;
  const bool link = aActions & kDragLink;
  if (aOwn && move) {
    return nsIDragService::DRAGDROP_ACTION_MOVE;
  }
  if (copy) {
    return nsIDragService::DRAGDROP_ACTION_COPY;
  }
  if (move) {
    return nsIDragService::DRAGDROP_ACTION_MOVE;
  }
  if (link) {
    return nsIDragService::DRAGDROP_ACTION_LINK;
  }
  return nsIDragService::DRAGDROP_ACTION_COPY;
}

DragAction WireAction(uint32_t aAction) {
  if (aAction & nsIDragService::DRAGDROP_ACTION_MOVE) {
    return DragAction::Move;
  }
  if (aAction & nsIDragService::DRAGDROP_ACTION_COPY) {
    return DragAction::Copy;
  }
  if (aAction & nsIDragService::DRAGDROP_ACTION_LINK) {
    return DragAction::Link;
  }
  return DragAction::Declined;
}

uint32_t GeckoAction(DragAction aAction) {
  switch (aAction) {
    case DragAction::Copy:
      return nsIDragService::DRAGDROP_ACTION_COPY;
    case DragAction::Move:
      return nsIDragService::DRAGDROP_ACTION_MOVE;
    case DragAction::Link:
      return nsIDragService::DRAGDROP_ACTION_LINK;
    case DragAction::Declined:
      return nsIDragService::DRAGDROP_ACTION_NONE;
  }
  return nsIDragService::DRAGDROP_ACTION_NONE;
}

already_AddRefed<RikkaDragSession> CurrentSession(nsIWidget* aWidget) {
  RefPtr<RikkaDragService> service = RikkaDragService::GetInstance();
  nsCOMPtr<nsIDragSession> session;
  service->GetCurrentSession(aWidget, getter_AddRefs(session));
  RefPtr<RikkaDragSession> current =
      static_cast<RikkaDragSession*>(session.get());
  return current.forget();
}

void DispatchDrag(RikkaWidget* aWidget, EventMessage aMessage,
                  const LayoutDeviceIntPoint& aPoint, Modifiers aModifiers) {
  WidgetDragEvent event(true, aMessage, aWidget);
  event.mRefPoint = aPoint;
  event.mModifiers = aModifiers;
  event.AssignEventTime(WidgetEventTime());
  aWidget->DispatchInputEvent(&event);
}

void SendStatus(RikkaWidget* aWidget, RikkaDragSession* aSession) {
  DragAction action = DragAction::Declined;
  if (aSession) {
    bool canDrop = false;
    uint32_t dragAction = nsIDragService::DRAGDROP_ACTION_NONE;
    aSession->GetCanDrop(&canDrop);
    aSession->GetDragAction(&dragAction);
    if (canDrop) {
      action = WireAction(dragAction);
    }
  }
  if (Display* display = Display::Get()) {
    display->Send(PacketWriter::For(GeckoOp::DragStatus)
                      .U32(aWidget->View())
                      .U8(uint8_t(action)));
  }
}

}  // namespace

NS_IMPL_ISUPPORTS_INHERITED0(RikkaDragSession, nsBaseDragSession)

already_AddRefed<RikkaDragService> RikkaDragService::GetInstance() {
  if (!sService) {
    sService = new RikkaDragService();
    ClearOnShutdown(&sService);
  }
  RefPtr<RikkaDragService> service = sService.get();
  return service.forget();
}

already_AddRefed<nsIDragSession> RikkaDragService::CreateDragSession() {
  RefPtr<nsIDragSession> session = new RikkaDragSession();
  return session.forget();
}

nsresult RikkaDragSession::InvokeDragSessionImpl(
    nsIWidget* aWidget, nsIArray* aTransferables,
    const Maybe<CSSIntRegion>& aRegion, uint32_t aActionType) {
  RikkaWidget* widget = RikkaWidget::FromWidget(aWidget);
  Display* display = Display::Get();
  uint32_t count = 0;
  aTransferables->GetLength(&count);
  if (!widget || !display || count == 0) {
    return NS_ERROR_FAILURE;
  }
  nsCOMPtr<nsITransferable> first = do_QueryElementAt(aTransferables, 0);
  if (!first) {
    return NS_ERROR_FAILURE;
  }
  mSourceTransferables = aTransferables;
  uint32_t serial = sNextSerial++;
  mOutgoingSerial = Some(serial);
  const uint32_t allowed = aActionType & (kDragCopy | kDragMove | kDragLink);
  Start(widget, first, serial, aRegion,
        uint8_t(allowed ? allowed : kDragCopy | kDragMove));
  return NS_OK;
}

void RikkaDragSession::Start(RikkaWidget* aWidget, nsITransferable* aSource,
                             uint32_t aSerial,
                             const Maybe<CSSIntRegion>& aRegion,
                             uint8_t aActions) {
  Display* display = Display::Get();
  nsTArray<nsCString> mimes;
  ExportedMimes(aSource, mimes);

  LayoutDeviceIntRect dragRect;
  RefPtr<gfx::SourceSurface> surface;
  nsPresContext* presContext = nullptr;
  RefPtr<gfx::DataSourceSurface> data;
  UniqueFileHandle pixels;
  if (NS_SUCCEEDED(DrawDrag(mSourceNode, aRegion, mScreenPosition, &dragRect,
                            &surface, &presContext)) &&
      surface) {
    data = surface->GetDataSurface();
    pixels = PixelsToMemfd(data, "rikka-drag-icon");
  }

  PacketWriter start = PacketWriter::For(GeckoOp::DragStart);
  start.U32(aWidget->View()).U32(aSerial).Strs(mimes).U8(aActions);
  if (pixels) {
    const gfx::IntSize size = data->GetSize();
    const double scale = aWidget->Scale();
    start.U8(1)
        .Img(Image{uint32_t(size.width), uint32_t(size.height),
                   int32_t(mScreenPosition.x * scale) - dragRect.x,
                   int32_t(mScreenPosition.y * scale) - dragRect.y})
        .Fd(pixels.get());
  } else {
    start.U8(0);
  }
  display->Send(start);
}

nsITransferable* RikkaDragSession::SourceTransferable(uint32_t aItem) const {
  if (!mSourceTransferables) {
    return nullptr;
  }
  nsCOMPtr<nsITransferable> transferable =
      do_QueryElementAt(mSourceTransferables, aItem);
  return transferable.get();
}

void RikkaDragSession::SetForeign(uint32_t aSerial,
                                  nsTArray<nsCString>&& aMimes) {
  mForeignSerial = aSerial;
  mForeignMimes = std::move(aMimes);
  mFetched.Clear();
  mSourceTransferables = nullptr;
  mOutgoingSerial.reset();
}

void RikkaDragSession::Serve(const nsACString& aMime, UniqueFileHandle aFd) {
  nsITransferable* source = SourceTransferable(0);
  nsTArray<uint8_t> data;
  if (!source || !ExportData(source, aMime, data)) {
    return;
  }
  WriteAllInBackground(std::move(aFd), std::move(data));
}

const nsTArray<uint8_t>* RikkaDragSession::Fetch(const nsACString& aMime) {
  if (const auto fetched = mFetched.Lookup(aMime)) {
    return &fetched.Data();
  }
  Display* display = Display::Get();
  UniqueFileHandle read;
  UniqueFileHandle write;
  if (!display || !MakePipe(&read, &write)) {
    return nullptr;
  }
  display->Send(PacketWriter::For(GeckoOp::DragRead)
                    .U32(mForeignSerial)
                    .Str(aMime)
                    .Fd(write.get()));
  write = nullptr;
  nsTArray<uint8_t> data;
  if (!ReadAll(read.get(), TimeDuration::FromSeconds(kDropPatienceSeconds),
               data)) {
    return nullptr;
  }
  return &mFetched.InsertOrUpdate(aMime, std::move(data));
}

NS_IMETHODIMP
RikkaDragSession::GetData(nsITransferable* aTransferable, uint32_t aItem) {
  if (!aTransferable) {
    return NS_ERROR_INVALID_ARG;
  }
  nsTArray<nsCString> flavors;
  if (NS_FAILED(aTransferable->FlavorsTransferableCanImport(flavors))) {
    return NS_ERROR_FAILURE;
  }
  if (mSourceTransferables) {
    nsITransferable* source = SourceTransferable(aItem);
    if (!source) {
      return NS_ERROR_FAILURE;
    }
    for (const nsCString& flavor : flavors) {
      nsCOMPtr<nsISupports> data;
      if (NS_SUCCEEDED(
              source->GetTransferData(flavor.get(), getter_AddRefs(data))) &&
          NS_SUCCEEDED(aTransferable->SetTransferData(flavor.get(), data))) {
        return NS_OK;
      }
    }
    return NS_ERROR_FAILURE;
  }
  for (const nsCString& flavor : flavors) {
    nsAutoCString mime;
    if (!PickMime(mForeignMimes, flavor, mime)) {
      continue;
    }
    const nsTArray<uint8_t>* bytes = Fetch(mime);
    if (!bytes) {
      continue;
    }
    nsCOMPtr<nsISupports> data = ImportData(flavor, mime, *bytes, aItem);
    if (data &&
        NS_SUCCEEDED(aTransferable->SetTransferData(flavor.get(), data))) {
      return NS_OK;
    }
  }
  return NS_ERROR_FAILURE;
}

NS_IMETHODIMP
RikkaDragSession::GetNumDropItems(uint32_t* aNumItems) {
  if (mSourceTransferables) {
    return mSourceTransferables->GetLength(aNumItems);
  }
  *aNumItems = 1;
  if (mForeignMimes.Contains(nsDependentCString(kUriList))) {
    if (const nsTArray<uint8_t>* list = Fetch(nsDependentCString(kUriList))) {
      *aNumItems = std::max<uint32_t>(1, FileCount(*list));
    }
  }
  return NS_OK;
}

NS_IMETHODIMP
RikkaDragSession::IsDataFlavorSupported(const char* aDataFlavor,
                                        bool* aSupported) {
  *aSupported = false;
  nsDependentCString flavor(aDataFlavor);
  if (mSourceTransferables) {
    nsITransferable* source = SourceTransferable(0);
    nsTArray<nsCString> flavors;
    if (source && NS_SUCCEEDED(source->FlavorsTransferableCanExport(flavors))) {
      *aSupported = flavors.Contains(flavor);
    }
    return NS_OK;
  }
  nsAutoCString mime;
  *aSupported = PickMime(mForeignMimes, flavor, mime);
  return NS_OK;
}

bool RikkaDragSession::MustUpdateDataTransfer(EventMessage aMessage) {
  return aMessage == eDrop;
}

nsresult RikkaDragSession::EndDragSessionImpl(bool aDoneDrag,
                                              uint32_t aKeyModifiers) {
  if (Display* display = Display::Get()) {
    display->Send(PacketWriter::For(GeckoOp::DragFinish)
                      .U32(mOutgoingSerial.valueOr(mForeignSerial)));
  }
  nsresult rv = nsBaseDragSession::EndDragSessionImpl(aDoneDrag, aKeyModifiers);
  mSourceTransferables = nullptr;
  mOutgoingSerial.reset();
  mForeignMimes.Clear();
  mFetched.Clear();
  return rv;
}

void DragEnter(RikkaWidget* aWidget, uint32_t aSerial,
               const LayoutDeviceIntPoint& aPoint, nsTArray<nsCString>&& aMimes,
               uint8_t aActions, bool aOwn, Modifiers aModifiers) {
  RefPtr<RikkaDragSession> session = CurrentSession(aWidget);
  if (aOwn) {
    if (!session || !session->OutgoingSerial()) {
      return;
    }
  } else {
    RefPtr<RikkaDragService> service = RikkaDragService::GetInstance();
    session = static_cast<RikkaDragSession*>(service->StartDragSession(aWidget));
    if (!session) {
      return;
    }
    session->SetForeign(aSerial, std::move(aMimes));
  }
  session->SetDragAction(DragActionFor(aActions, aOwn));
  session->SetDragEndPoint(aPoint.x, aPoint.y);
  DispatchDrag(aWidget, eDragEnter, aPoint, aModifiers);
  DragMotion(aWidget, aPoint, aModifiers);
}

void DragMotion(RikkaWidget* aWidget, const LayoutDeviceIntPoint& aPoint,
                Modifiers aModifiers) {
  RefPtr<RikkaDragSession> session = CurrentSession(aWidget);
  if (!session) {
    return;
  }
  session->SetDragEndPoint(aPoint.x, aPoint.y);
  if (session->OutgoingSerial()) {
    session->FireDragEventAtSource(eDrag, aModifiers);
  }
  DispatchDrag(aWidget, eDragOver, aPoint, aModifiers);
  SendStatus(aWidget, session);
}

void DragLeave(RikkaWidget* aWidget) {
  RefPtr<RikkaDragSession> session = CurrentSession(aWidget);
  if (!session) {
    return;
  }
  DispatchDrag(aWidget, eDragExit, LayoutDeviceIntPoint(), 0);
  SendStatus(aWidget, nullptr);
  if (!session->OutgoingSerial()) {
    session->EndDragSession(false, 0);
  }
}

void DragDrop(RikkaWidget* aWidget, const LayoutDeviceIntPoint& aPoint,
              Modifiers aModifiers) {
  RefPtr<RikkaDragSession> session = CurrentSession(aWidget);
  if (!session) {
    return;
  }
  bool canDrop = false;
  session->GetCanDrop(&canDrop);
  session->SetDragEndPoint(aPoint.x, aPoint.y);
  DispatchDrag(aWidget, canDrop ? eDrop : eDragExit, aPoint, aModifiers);
  session->EndDragSession(true, aModifiers);
}

bool CancelOutgoingDrag() {
  RefPtr<RikkaDragSession> session = CurrentSession(nullptr);
  if (!session || !session->OutgoingSerial()) {
    return false;
  }
  session->SetDragAction(nsIDragService::DRAGDROP_ACTION_NONE);
  session->UserCancelled();
  session->EndDragSession(false, 0);
  return true;
}

void HandleDragSend(PacketReader& aPacket) {
  uint32_t serial;
  nsCString mime;
  UniqueFileHandle fd;
  if (!aPacket.U32(&serial) || !aPacket.Str(&mime) || !aPacket.Fd(&fd) ||
      !aPacket.Finish()) {
    NS_WARNING("Malformed Rikka drag request");
    return;
  }
  RefPtr<RikkaDragSession> session = CurrentSession(nullptr);
  if (session && session->OutgoingSerial() == Some(serial)) {
    session->Serve(mime, std::move(fd));
  }
}

void HandleDragEnded(PacketReader& aPacket) {
  uint32_t serial;
  DragAction action;
  if (!aPacket.U32(&serial) || !aPacket.Enum(&action, 4) ||
      !aPacket.Finish()) {
    NS_WARNING("Malformed Rikka drag end");
    return;
  }
  RefPtr<RikkaDragSession> session = CurrentSession(nullptr);
  if (!session || session->OutgoingSerial() != Some(serial)) {
    return;
  }
  session->SetDragAction(GeckoAction(action));
  session->EndDragSession(action != DragAction::Declined, 0);
}

}  // namespace mozilla::rikka

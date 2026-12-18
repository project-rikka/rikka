/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "Embedding.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

#include "RikkaClipboard.h"
#include "RikkaDragService.h"
#include "RikkaVsyncSource.h"
#include "RikkaWidget.h"
#include "mozilla/ClearOnShutdown.h"
#include "mozilla/Maybe.h"
#include "mozilla/StaticPtr.h"
#include "mozilla/widget/Screen.h"
#include "mozilla/widget/ScreenManager.h"
#include "nsThreadUtils.h"
#include "nsXULAppAPI.h"
#include "prenv.h"

namespace mozilla::rikka {

namespace {

constexpr const char* kDisplayVariable = "RIKKA_GECKO_DISPLAY";
constexpr const char* kRenderNodeVariable = "RIKKA_GECKO_RENDER_NODE";
constexpr time_t kSendPatienceSeconds = 10;
constexpr float kBaseDpi = 96.0f;

StaticRefPtr<Display> sDisplay;
bool sDisplayResolved = false;
Maybe<ViewOpening> sOpening;

UniqueFileHandle SocketFromEnvironment() {
  const char* value = PR_GetEnv(kDisplayVariable);
  if (!value || !*value) {
    return nullptr;
  }
  char* end = nullptr;
  errno = 0;
  long socket = strtol(value, &end, 10);
  if (errno || *end || socket <= STDERR_FILENO || socket > INT_MAX) {
    NS_WARNING("RIKKA_GECKO_DISPLAY does not name a file descriptor");
    return nullptr;
  }
  int fd = int(socket);
  int descriptorFlags = fcntl(fd, F_GETFD);
  int statusFlags = fcntl(fd, F_GETFL);
  if (descriptorFlags < 0 || statusFlags < 0 ||
      fcntl(fd, F_SETFD, descriptorFlags | FD_CLOEXEC) < 0 ||
      fcntl(fd, F_SETFL, statusFlags & ~O_NONBLOCK) < 0) {
    NS_WARNING("RIKKA_GECKO_DISPLAY is not an open file descriptor");
    return nullptr;
  }
  struct timeval patience = {kSendPatienceSeconds, 0};
  if (setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &patience, sizeof(patience)) <
      0) {
    NS_WARNING("RIKKA_GECKO_DISPLAY is not a socket");
    return nullptr;
  }
  return UniqueFileHandle(fd);
}

bool IsViewMessage(EmbedderOp aOp) {
  switch (aOp) {
    case EmbedderOp::Geometry:
    case EmbedderOp::Visibility:
    case EmbedderOp::Focus:
    case EmbedderOp::Fullscreen:
    case EmbedderOp::PointerMotion:
    case EmbedderOp::PointerLeave:
    case EmbedderOp::PointerButton:
    case EmbedderOp::PointerRelative:
    case EmbedderOp::Scroll:
    case EmbedderOp::Pinch:
    case EmbedderOp::Hold:
    case EmbedderOp::Key:
    case EmbedderOp::Preedit:
    case EmbedderOp::Commit:
    case EmbedderOp::DragEnter:
    case EmbedderOp::DragMotion:
    case EmbedderOp::DragLeave:
    case EmbedderOp::DragDrop:
      return true;
    default:
      return false;
  }
}

}  // namespace

bool IsEmbedding() {
  static const bool sEmbedding = !!PR_GetEnv(kDisplayVariable);
  return sEmbedding;
}

const char* RenderNode() {
  if (!IsEmbedding()) {
    return nullptr;
  }
  const char* value = PR_GetEnv(kRenderNodeVariable);
  return value && *value ? value : nullptr;
}

AutoViewOpening::AutoViewOpening(const ViewOpening& aOpening) {
  MOZ_ASSERT(NS_IsMainThread());
  sOpening = Some(aOpening);
}

AutoViewOpening::~AutoViewOpening() {
  MOZ_ASSERT(NS_IsMainThread());
  sOpening.reset();
}

already_AddRefed<nsIClipboard> CreateClipboard() {
  nsCOMPtr<nsIClipboard> clipboard = new RikkaClipboard();
  return clipboard.forget();
}

already_AddRefed<nsIDragService> GetDragService() {
  nsCOMPtr<nsIDragService> service = RikkaDragService::GetInstance();
  return service.forget();
}

already_AddRefed<nsIWidget> CreateTopLevelWidget() {
  MOZ_ASSERT(NS_IsMainThread());
  Maybe<ViewOpening> opening = std::exchange(sOpening, Nothing());
  if (!opening || !Display::Get()) {
    return nsIWidget::CreateHeadlessWidget();
  }
  nsCOMPtr<nsIWidget> widget = new RikkaWidget(*opening);
  return widget.forget();
}

Display* Display::Get() {
  MOZ_ASSERT(NS_IsMainThread());
  if (sDisplayResolved) {
    return sDisplay;
  }
  sDisplayResolved = true;
  if (!XRE_IsParentProcess() || !IsEmbedding()) {
    return nullptr;
  }
  UniqueFileHandle socket = SocketFromEnvironment();
  if (!socket) {
    return nullptr;
  }
  sDisplay = new Display(std::move(socket));
  sDisplay->Start();
  RunOnShutdown(
      [] {
        if (RefPtr<Display> display = sDisplay.get()) {
          display->Shutdown();
        }
        sDisplay = nullptr;
      },
      ShutdownPhase::XPCOMWillShutdown);
  return sDisplay;
}

Display::Display(UniqueFileHandle aSocket)
    : mSocket(std::move(aSocket)),
      mSendLock("rikka::Display::mSendLock"),
      mVsyncLock("rikka::Display::mVsyncLock") {}

Display::~Display() = default;

void Display::Start() {
  RefPtr<Display> self = this;
  nsresult rv = NS_NewNamedThread(
      "RikkaDisplay", getter_AddRefs(mReader),
      NS_NewRunnableFunction("rikka::Display::Read", [self] { self->Read(); }));
  if (NS_FAILED(rv)) {
    NS_WARNING("Failed to start the Rikka display reader");
  }
}

void Display::Shutdown() {
  MOZ_ASSERT(NS_IsMainThread());
  shutdown(mSocket.get(), SHUT_RDWR);
  if (nsCOMPtr<nsIThread> reader = std::move(mReader)) {
    reader->Shutdown();
  }
  {
    MutexAutoLock lock(mVsyncLock);
    mVsync.Clear();
  }
  mWidgets.Clear();
}

void Display::Send(const PacketWriter& aPacket) {
  MutexAutoLock lock(mSendLock);
  if (!aPacket.Send(mSocket.get())) {
    NS_WARNING("Failed to send a Rikka display packet");
  }
}

void Display::Read() {
  RefPtr<Display> self = this;
  for (;;) {
    Maybe<PacketReader> packet;
    PacketReader::Receipt receipt = PacketReader::Receive(mSocket.get(), packet);
    if (receipt == PacketReader::Receipt::Closed) {
      return;
    }
    if (receipt == PacketReader::Receipt::Failed) {
      NS_WARNING("The embedder sent an unreadable display packet");
      return;
    }
    if (EmbedderOp(packet->Opcode()) == EmbedderOp::Frame) {
      if (!Frame(*packet)) {
        NS_WARNING("Malformed Rikka frame packet");
      }
      continue;
    }
    NS_DispatchToMainThread(NS_NewRunnableFunction(
        "rikka::Display::Handle",
        [self, packet = std::move(*packet)]() mutable {
          self->Handle(std::move(packet));
        }));
  }
}

bool Display::Frame(PacketReader& aPacket) {
  uint32_t view;
  uint64_t time;
  uint64_t period;
  if (!aPacket.U32(&view) || !aPacket.U64(&time) || !aPacket.U64(&period) ||
      !aPacket.Finish()) {
    return false;
  }
  RefPtr<RikkaVsyncSource> source;
  {
    MutexAutoLock lock(mVsyncLock);
    source = mVsync.Get(view);
  }
  if (source) {
    source->OnFrame(time, period);
  }
  return true;
}

void Display::Handle(PacketReader&& aPacket) {
  MOZ_ASSERT(NS_IsMainThread());
  EmbedderOp op = EmbedderOp(aPacket.Opcode());
  if (IsViewMessage(op)) {
    uint32_t view;
    if (!aPacket.U32(&view)) {
      NS_WARNING("Malformed Rikka view packet");
      return;
    }
    if (RefPtr<RikkaWidget> widget = mWidgets.Get(view)) {
      widget->Handle(op, aPacket);
    }
    return;
  }
  switch (op) {
    case EmbedderOp::Selection:
      HandleSelection(aPacket);
      return;
    case EmbedderOp::SelectionSend:
      HandleSelectionSend(aPacket);
      return;
    case EmbedderOp::DragSend:
      HandleDragSend(aPacket);
      return;
    case EmbedderOp::DragEnded:
      HandleDragEnded(aPacket);
      return;
    default:
      NS_WARNING("Unknown Rikka display packet");
      return;
  }
}

void Display::AddWidget(uint32_t aView, RikkaWidget* aWidget) {
  MOZ_ASSERT(NS_IsMainThread());
  mWidgets.InsertOrUpdate(aView, aWidget);
}

void Display::RemoveWidget(uint32_t aView) {
  MOZ_ASSERT(NS_IsMainThread());
  mWidgets.Remove(aView);
  mGeometries.Remove(aView);
  RefreshScreens();
}

void Display::AddVsync(uint32_t aView, RikkaVsyncSource* aSource) {
  MutexAutoLock lock(mVsyncLock);
  mVsync.InsertOrUpdate(aView, aSource);
}

void Display::RemoveVsync(uint32_t aView) {
  MutexAutoLock lock(mVsyncLock);
  mVsync.Remove(aView);
}

void Display::ViewGeometry(uint32_t aView, const LayoutDeviceIntSize& aSize,
                           double aScale) {
  MOZ_ASSERT(NS_IsMainThread());
  mGeometries.InsertOrUpdate(aView, Geometry{aSize, aScale});
  RefreshScreens();
}

void Display::RefreshScreens() {
  if (mGeometries.IsEmpty()) {
    return;
  }
  LayoutDeviceIntSize extent;
  double largestScale = 0.0;
  for (const Geometry& geometry : mGeometries.Values()) {
    extent.width = std::max(extent.width, geometry.mSize.width);
    extent.height = std::max(extent.height, geometry.mSize.height);
    largestScale = std::max(largestScale, geometry.mScale);
  }
  LayoutDeviceIntRect rect(LayoutDeviceIntPoint(), extent);
  const float scale = float(largestScale);
  AutoTArray<RefPtr<widget::Screen>, 1> screens;
  screens.AppendElement(MakeRefPtr<widget::Screen>(
      rect, rect, 24, 24, 0, DesktopToLayoutDeviceScale(scale),
      CSSToLayoutDeviceScale(scale), kBaseDpi * scale,
      widget::Screen::IsPseudoDisplay::No, widget::Screen::IsHDR::No, 80.0f,
      1000.0f));
  widget::ScreenManager::Refresh(std::move(screens));
}

}  // namespace mozilla::rikka

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaSurface.h"

#include <sys/socket.h>

#include "nsThreadUtils.h"

namespace mozilla::rikka {

already_AddRefed<RikkaSurface> RikkaSurface::Open(UniqueFileHandle aSocket) {
  if (!aSocket) {
    return nullptr;
  }
  RefPtr<RikkaSurface> surface = new RikkaSurface(std::move(aSocket));
  surface->Start();
  return surface.forget();
}

RikkaSurface::RikkaSurface(UniqueFileHandle aSocket)
    : mSocket(std::move(aSocket)),
      mSendLock("rikka::RikkaSurface::mSendLock"),
      mMutex("rikka::RikkaSurface::mMutex"),
      mChanged(mMutex, "rikka::RikkaSurface::mChanged") {}

void RikkaSurface::Start() {
  RefPtr<RikkaSurface> self = this;
  nsresult rv = NS_NewNamedThread(
      "RikkaSurface", getter_AddRefs(mReader),
      NS_NewRunnableFunction("rikka::RikkaSurface::Read",
                             [self] { self->Read(); }));
  if (NS_FAILED(rv)) {
    MutexAutoLock lock(mMutex);
    mClosed = true;
  }
}

void RikkaSurface::Read() {
  for (;;) {
    Maybe<PacketReader> packet;
    PacketReader::Receipt receipt = PacketReader::Receive(mSocket.get(), packet);
    if (receipt != PacketReader::Receipt::Packet) {
      break;
    }
    switch (SurfaceEmbedderOp(packet->Opcode())) {
      case SurfaceEmbedderOp::Formats: {
        SurfaceFormats formats;
        uint32_t count;
        bool valid = packet->U32(&count);
        for (uint32_t index = 0; valid && index < count; index++) {
          SurfaceFormat format;
          valid = packet->U32(&format.mFourcc) &&
                  packet->U64(&format.mModifier);
          formats.mFormats.AppendElement(format);
        }
        if (!valid || !packet->Finish()) {
          NS_WARNING("Malformed Rikka surface formats");
          break;
        }
        MutexAutoLock lock(mMutex);
        mFormats = Some(std::move(formats));
        mChanged.NotifyAll();
        break;
      }
      case SurfaceEmbedderOp::Released: {
        uint32_t buffer;
        if (!packet->U32(&buffer) || !packet->Finish()) {
          NS_WARNING("Malformed Rikka surface release");
          break;
        }
        MutexAutoLock lock(mMutex);
        mBusy.Remove(buffer);
        mChanged.NotifyAll();
        break;
      }
      default:
        NS_WARNING("Unknown Rikka surface packet");
        break;
    }
  }
  MutexAutoLock lock(mMutex);
  mClosed = true;
  mBusy.Clear();
  mChanged.NotifyAll();
}

bool RikkaSurface::Send(const PacketWriter& aPacket) {
  MutexAutoLock lock(mSendLock);
  return aPacket.Send(mSocket.get());
}

Maybe<SurfaceFormats> RikkaSurface::WaitForFormats(TimeDuration aPatience) {
  const TimeStamp deadline = TimeStamp::Now() + aPatience;
  MutexAutoLock lock(mMutex);
  while (!mFormats && !mClosed) {
    const TimeDuration remaining = deadline - TimeStamp::Now();
    if (remaining <= TimeDuration()) {
      return Nothing();
    }
    mChanged.Wait(remaining);
  }
  if (!mFormats) {
    return Nothing();
  }
  SurfaceFormats copy;
  copy.mFormats = mFormats->mFormats.Clone();
  return Some(std::move(copy));
}

uint32_t RikkaSurface::NewBufferId() {
  MutexAutoLock lock(mMutex);
  return mNextId++;
}

bool RikkaSurface::AddDmabuf(uint32_t aId, uint32_t aWidth, uint32_t aHeight,
                             const SurfaceFormat& aFormat,
                             const nsTArray<SurfacePlane>& aPlanes) {
  PacketWriter packet = PacketWriter::For(SurfaceGeckoOp::Dmabuf);
  packet.U32(aId).U32(aWidth).U32(aHeight).U32(aFormat.mFourcc).U64(
      aFormat.mModifier);
  packet.U32(aPlanes.Length());
  for (const SurfacePlane& plane : aPlanes) {
    packet.Fd(plane.mFd).U32(plane.mOffset).U32(plane.mStride);
  }
  return Send(packet);
}

bool RikkaSurface::AddShm(uint32_t aId, uint32_t aWidth, uint32_t aHeight,
                          uint32_t aStride, int aMemory) {
  return Send(PacketWriter::For(SurfaceGeckoOp::Shm)
                  .U32(aId)
                  .U32(aWidth)
                  .U32(aHeight)
                  .U32(aStride)
                  .Fd(aMemory));
}

bool RikkaSurface::Present(uint32_t aId, const nsTArray<DeviceRect>& aDamage,
                           int aFence) {
  {
    MutexAutoLock lock(mMutex);
    if (mClosed) {
      return false;
    }
    mBusy.Insert(aId);
  }
  PacketWriter packet = PacketWriter::For(SurfaceGeckoOp::Present);
  packet.U32(aId).U32(aDamage.Length());
  for (const DeviceRect& rect : aDamage) {
    packet.Rect(rect);
  }
  if (aFence >= 0) {
    packet.U8(1).Fd(aFence);
  } else {
    packet.U8(0);
  }
  if (Send(packet)) {
    return true;
  }
  MutexAutoLock lock(mMutex);
  mBusy.Remove(aId);
  return false;
}

void RikkaSurface::Destroy(uint32_t aId) {
  {
    MutexAutoLock lock(mMutex);
    mBusy.Remove(aId);
  }
  Send(PacketWriter::For(SurfaceGeckoOp::Destroy).U32(aId));
}

bool RikkaSurface::IsBusy(uint32_t aId) {
  MutexAutoLock lock(mMutex);
  return mBusy.Contains(aId);
}

bool RikkaSurface::WaitForRelease(uint32_t aId, TimeDuration aPatience) {
  const TimeStamp deadline = TimeStamp::Now() + aPatience;
  MutexAutoLock lock(mMutex);
  while (mBusy.Contains(aId)) {
    const TimeDuration remaining = deadline - TimeStamp::Now();
    if (remaining <= TimeDuration()) {
      return false;
    }
    mChanged.Wait(remaining);
  }
  return true;
}

bool RikkaSurface::IsClosed() {
  MutexAutoLock lock(mMutex);
  return mClosed;
}

void RikkaSurface::Shutdown() {
  shutdown(mSocket.get(), SHUT_RDWR);
  if (nsCOMPtr<nsIThread> reader = std::move(mReader)) {
    reader->AsyncShutdown();
  }
}

}  // namespace mozilla::rikka

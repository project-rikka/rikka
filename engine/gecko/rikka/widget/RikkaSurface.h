/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaSurface_h
#define mozilla_rikka_RikkaSurface_h

#include "Wire.h"
#include "mozilla/CondVar.h"
#include "mozilla/Maybe.h"
#include "mozilla/Mutex.h"
#include "mozilla/TimeStamp.h"
#include "nsCOMPtr.h"
#include "nsIThread.h"
#include "nsISupportsImpl.h"
#include "nsTHashSet.h"

namespace mozilla::rikka {

struct SurfaceFormat {
  uint32_t mFourcc = 0;
  uint64_t mModifier = 0;
};

struct SurfaceFormats {
  nsTArray<SurfaceFormat> mFormats;
};

struct SurfacePlane {
  int mFd = -1;
  uint32_t mOffset = 0;
  uint32_t mStride = 0;
};

class RikkaSurface final {
 public:
  NS_INLINE_DECL_THREADSAFE_REFCOUNTING(RikkaSurface)

  static already_AddRefed<RikkaSurface> Open(UniqueFileHandle aSocket);

  Maybe<SurfaceFormats> WaitForFormats(TimeDuration aPatience);
  uint32_t NewBufferId();
  bool AddDmabuf(uint32_t aId, uint32_t aWidth, uint32_t aHeight,
                 const SurfaceFormat& aFormat,
                 const nsTArray<SurfacePlane>& aPlanes);
  bool AddShm(uint32_t aId, uint32_t aWidth, uint32_t aHeight,
              uint32_t aStride, int aMemory);
  bool Present(uint32_t aId, const nsTArray<DeviceRect>& aDamage, int aFence);
  void Destroy(uint32_t aId);
  bool IsBusy(uint32_t aId);
  bool WaitForRelease(uint32_t aId, TimeDuration aPatience);
  bool IsClosed();
  void Shutdown();

 private:
  explicit RikkaSurface(UniqueFileHandle aSocket);
  ~RikkaSurface() = default;

  void Start();
  void Read();
  bool Send(const PacketWriter& aPacket);

  UniqueFileHandle mSocket;
  Mutex mSendLock MOZ_UNANNOTATED;
  Mutex mMutex;
  CondVar mChanged;
  Maybe<SurfaceFormats> mFormats MOZ_GUARDED_BY(mMutex);
  nsTHashSet<uint32_t> mBusy MOZ_GUARDED_BY(mMutex);
  bool mClosed MOZ_GUARDED_BY(mMutex) = false;
  uint32_t mNextId MOZ_GUARDED_BY(mMutex) = 1;
  nsCOMPtr<nsIThread> mReader;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaSurface_h

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaVsyncSource_h
#define mozilla_rikka_RikkaVsyncSource_h

#include "VsyncSource.h"
#include "mozilla/Maybe.h"
#include "mozilla/Mutex.h"
#include "mozilla/TimeStamp.h"
#include "nsCOMPtr.h"
#include "nsITimer.h"

namespace mozilla::rikka {

class RikkaVsyncSource final : public gfx::VsyncSource {
 public:
  explicit RikkaVsyncSource(uint32_t aView);

  void OnFrame(uint64_t aTimeNanos, uint64_t aPeriodNanos);
  void SetHostVisible(bool aVisible);

  TimeDuration GetVsyncRate() override;
  void EnableVsync() override;
  void DisableVsync() override;
  bool IsVsyncEnabled() override;
  void Shutdown() override;

 private:
  ~RikkaVsyncSource() override = default;

  Maybe<bool> ChangeWanted(const MutexAutoLock& aProofOfLock);
  void AnnounceWanted(const Maybe<bool>& aWanted);
  void WatchHidden();
  void HiddenTick();

  Mutex mMutex;
  const uint32_t mView;
  bool mEnabled MOZ_GUARDED_BY(mMutex) = false;
  bool mHostVisible MOZ_GUARDED_BY(mMutex) = true;
  bool mWanted MOZ_GUARDED_BY(mMutex) = false;
  bool mShutdown MOZ_GUARDED_BY(mMutex) = false;
  TimeDuration mRate MOZ_GUARDED_BY(mMutex);
  TimeStamp mLastVsync MOZ_GUARDED_BY(mMutex);
  nsCOMPtr<nsITimer> mHiddenTimer;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RikkaVsyncSource_h

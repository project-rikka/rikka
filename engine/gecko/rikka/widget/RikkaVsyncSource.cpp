/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaVsyncSource.h"

#include <cmath>

#include "Embedding.h"
#include "mozilla/StaticPrefs_layout.h"
#include "nsThreadUtils.h"

namespace mozilla::rikka {

static constexpr double kDefaultRefreshRate = 60.0;
static constexpr double kTimestampToleranceMs = 50.0;
static constexpr double kMinPeriodMs = 1.0;
static constexpr double kMaxPeriodMs = 1000.0;

RikkaVsyncSource::RikkaVsyncSource(uint32_t aView)
    : mMutex("rikka::RikkaVsyncSource"),
      mView(aView),
      mRate(TimeDuration::FromMilliseconds(1000.0 / kDefaultRefreshRate)),
      mLastVsync(TimeStamp::Now()) {}

void RikkaVsyncSource::OnFrame(uint64_t aTimeNanos, uint64_t aPeriodNanos) {
  const TimeStamp now = TimeStamp::Now();
  const TimeStamp reported = TimeStamp::FromSystemTime(
      BaseTimeDurationPlatformUtils::TicksFromMilliseconds(double(aTimeNanos) /
                                                           1e6));
  const TimeStamp vsync =
      std::abs((now - reported).ToMilliseconds()) < kTimestampToleranceMs
          ? reported
          : now;
  TimeDuration rate;
  {
    MutexAutoLock lock(mMutex);
    if (!mEnabled || mShutdown) {
      return;
    }
    const double periodMs = double(aPeriodNanos) / 1e6;
    if (periodMs >= kMinPeriodMs && periodMs <= kMaxPeriodMs) {
      mRate = TimeDuration::FromMilliseconds(periodMs);
    }
    mLastVsync = vsync;
    rate = mRate;
  }
  NotifyVsync(vsync, vsync + rate);
}

void RikkaVsyncSource::SetHostVisible(bool aVisible) {
  MOZ_ASSERT(NS_IsMainThread());
  Maybe<bool> wanted;
  {
    MutexAutoLock lock(mMutex);
    mHostVisible = aVisible;
    wanted = ChangeWanted(lock);
  }
  AnnounceWanted(wanted);
}

TimeDuration RikkaVsyncSource::GetVsyncRate() {
  MutexAutoLock lock(mMutex);
  return mRate;
}

void RikkaVsyncSource::EnableVsync() {
  MOZ_ASSERT(NS_IsMainThread());
  Maybe<bool> wanted;
  {
    MutexAutoLock lock(mMutex);
    if (mEnabled || mShutdown) {
      return;
    }
    mEnabled = true;
    mLastVsync = TimeStamp::Now();
    wanted = ChangeWanted(lock);
  }
  AnnounceWanted(wanted);
  WatchHidden();
}

void RikkaVsyncSource::DisableVsync() {
  MOZ_ASSERT(NS_IsMainThread());
  Maybe<bool> wanted;
  {
    MutexAutoLock lock(mMutex);
    if (!mEnabled || mShutdown) {
      return;
    }
    mEnabled = false;
    wanted = ChangeWanted(lock);
  }
  AnnounceWanted(wanted);
  if (nsCOMPtr<nsITimer> timer = std::move(mHiddenTimer)) {
    timer->Cancel();
  }
}

bool RikkaVsyncSource::IsVsyncEnabled() {
  MutexAutoLock lock(mMutex);
  return mEnabled;
}

void RikkaVsyncSource::Shutdown() {
  MOZ_ASSERT(NS_IsMainThread());
  Maybe<bool> wanted;
  {
    MutexAutoLock lock(mMutex);
    mShutdown = true;
    wanted = ChangeWanted(lock);
  }
  AnnounceWanted(wanted);
  if (nsCOMPtr<nsITimer> timer = std::move(mHiddenTimer)) {
    timer->Cancel();
  }
}

Maybe<bool> RikkaVsyncSource::ChangeWanted(const MutexAutoLock& aProofOfLock) {
  const bool wanted = mEnabled && mHostVisible && !mShutdown;
  if (wanted == mWanted) {
    return Nothing();
  }
  mWanted = wanted;
  return Some(wanted);
}

void RikkaVsyncSource::AnnounceWanted(const Maybe<bool>& aWanted) {
  if (!aWanted) {
    return;
  }
  if (Display* display = Display::Get()) {
    display->Send(
        PacketWriter::For(GeckoOp::WantFrames).U32(mView).Flag(*aWanted));
  }
}

void RikkaVsyncSource::WatchHidden() {
  MOZ_ASSERT(NS_IsMainThread());
  if (mHiddenTimer) {
    return;
  }
  const uint32_t rate =
      std::max<uint32_t>(1, StaticPrefs::layout_throttled_frame_rate());
  RefPtr<RikkaVsyncSource> self = this;
  auto timer = NS_NewTimerWithCallback(
      [self](nsITimer*) { self->HiddenTick(); }, 1000 / rate,
      nsITimer::TYPE_REPEATING_SLACK, "rikka::RikkaVsyncSource::HiddenTick"_ns);
  if (timer.isOk()) {
    mHiddenTimer = timer.unwrap();
  }
}

void RikkaVsyncSource::HiddenTick() {
  MOZ_ASSERT(NS_IsMainThread());
  const uint32_t rate =
      std::max<uint32_t>(1, StaticPrefs::layout_throttled_frame_rate());
  const TimeDuration interval = TimeDuration::FromMilliseconds(1000.0 / rate);
  TimeStamp vsync;
  TimeDuration frame;
  {
    MutexAutoLock lock(mMutex);
    if (!mEnabled || mShutdown) {
      return;
    }
    const TimeStamp now = TimeStamp::Now();
    if (now - mLastVsync < interval) {
      return;
    }
    mLastVsync = now;
    vsync = now;
    frame = mRate;
  }
  NotifyVsync(vsync, vsync + frame);
}

}  // namespace mozilla::rikka

/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_Wire_h
#define mozilla_rikka_Wire_h

#include <stdint.h>

#include "mozilla/Maybe.h"
#include "mozilla/UniquePtrExtensions.h"
#include "nsString.h"
#include "nsTArray.h"

namespace mozilla::rikka {

constexpr size_t kMaxPacket = 64 * 1024;
constexpr size_t kMaxPacketFds = 8;

constexpr uint8_t kShift = 1;
constexpr uint8_t kControl = 2;
constexpr uint8_t kAlt = 4;
constexpr uint8_t kLogo = 8;

constexpr uint8_t kDragCopy = 1;
constexpr uint8_t kDragMove = 2;
constexpr uint8_t kDragLink = 4;

constexpr uint32_t kHintSpellcheck = 1;
constexpr uint32_t kHintAutoCapitalization = 2;
constexpr uint32_t kHintSensitive = 4;
constexpr uint32_t kHintMultiline = 8;

enum class EmbedderOp : uint16_t {
  Geometry = 1,
  Visibility = 2,
  Focus = 3,
  Fullscreen = 4,
  Frame = 5,
  PointerMotion = 6,
  PointerLeave = 7,
  PointerButton = 8,
  PointerRelative = 9,
  Scroll = 10,
  Pinch = 11,
  Hold = 12,
  Key = 13,
  Preedit = 14,
  Commit = 15,
  Selection = 16,
  SelectionSend = 17,
  DragEnter = 18,
  DragMotion = 19,
  DragLeave = 20,
  DragDrop = 21,
  DragSend = 22,
  DragEnded = 23,
};

enum class GeckoOp : uint16_t {
  ViewCreated = 1,
  ViewDestroyed = 2,
  Surface = 3,
  WantFrames = 4,
  Cursor = 5,
  CursorImage = 6,
  TextInputState = 7,
  Caret = 8,
  FullscreenRequest = 9,
  FocusRequest = 10,
  PointerLock = 11,
  SelectionOffer = 12,
  SelectionWithdraw = 13,
  SelectionRead = 14,
  DragStart = 15,
  DragStatus = 16,
  DragRead = 17,
  DragFinish = 18,
};

enum class SurfaceEmbedderOp : uint16_t {
  Formats = 1,
  Released = 2,
};

enum class SurfaceGeckoOp : uint16_t {
  Dmabuf = 1,
  Shm = 2,
  Present = 3,
  Destroy = 4,
};

enum class Button : uint8_t { Primary = 0, Middle = 1, Secondary = 2 };
enum class ScrollSource : uint8_t { Wheel = 0, Continuous = 1 };
enum class Phase : uint8_t { Began = 0, Moved = 1, Ended = 2, Cancelled = 3 };
enum class SelectionKind : uint8_t { Clipboard = 0, Primary = 1 };
enum class DragAction : uint8_t { Declined = 0, Copy = 1, Move = 2, Link = 3 };
enum class Purpose : uint8_t {
  Normal = 0,
  Digits = 1,
  Number = 2,
  Phone = 3,
  Url = 4,
  Email = 5,
  Password = 6,
  Date = 7,
  Time = 8,
  Datetime = 9,
};

struct DeviceRect {
  int32_t mX = 0;
  int32_t mY = 0;
  int32_t mWidth = 0;
  int32_t mHeight = 0;
};

struct Image {
  uint32_t mWidth = 0;
  uint32_t mHeight = 0;
  int32_t mHotspotX = 0;
  int32_t mHotspotY = 0;
};

class PacketWriter final {
 public:
  explicit PacketWriter(uint16_t aOpcode);

  template <typename Op>
  static PacketWriter For(Op aOpcode) {
    return PacketWriter(static_cast<uint16_t>(aOpcode));
  }

  PacketWriter& U8(uint8_t aValue);
  PacketWriter& U16(uint16_t aValue);
  PacketWriter& U32(uint32_t aValue);
  PacketWriter& U64(uint64_t aValue);
  PacketWriter& I32(int32_t aValue);
  PacketWriter& F32(float aValue);
  PacketWriter& F64(double aValue);
  PacketWriter& Flag(bool aValue);
  PacketWriter& Str(const nsACString& aValue);
  PacketWriter& Strs(const nsTArray<nsCString>& aValues);
  PacketWriter& Rect(const DeviceRect& aRect);
  PacketWriter& Img(const Image& aImage);
  PacketWriter& Fd(int aFd);

  bool Send(int aSocket) const;

 private:
  nsTArray<uint8_t> mBytes;
  nsTArray<int> mFds;
};

class PacketReader final {
 public:
  enum class Receipt { Packet, Closed, Failed };

  static Receipt Receive(int aSocket, Maybe<PacketReader>& aPacket);

  uint16_t Opcode() const { return mOpcode; }

  bool U8(uint8_t* aValue);
  bool U16(uint16_t* aValue);
  bool U32(uint32_t* aValue);
  bool U64(uint64_t* aValue);
  bool I32(int32_t* aValue);
  bool F32(float* aValue);
  bool F64(double* aValue);
  bool Flag(bool* aValue);
  bool Str(nsCString* aValue);
  bool Strs(nsTArray<nsCString>* aValues);
  bool Fd(UniqueFileHandle* aFd);
  bool Finish() const;

  template <typename E>
  bool Enum(E* aValue, uint8_t aCount) {
    uint8_t raw;
    if (!U8(&raw) || raw >= aCount) {
      return false;
    }
    *aValue = static_cast<E>(raw);
    return true;
  }

 private:
  PacketReader(nsTArray<uint8_t>&& aBytes, nsTArray<UniqueFileHandle>&& aFds,
               uint16_t aOpcode);

  bool Take(void* aOut, size_t aLength);

  nsTArray<uint8_t> mBytes;
  nsTArray<UniqueFileHandle> mFds;
  size_t mCursor = 0;
  size_t mNextFd = 0;
  uint16_t mOpcode = 0;
};

bool MakeSocketPair(UniqueFileHandle* aOurs, UniqueFileHandle* aTheirs);

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_Wire_h

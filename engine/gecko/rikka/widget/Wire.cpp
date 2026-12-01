/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "Wire.h"

#include <errno.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/uio.h>

#include "mozilla/EndianUtils.h"
#include "mozilla/Span.h"
#include "mozilla/Utf8.h"

namespace mozilla::rikka {

static constexpr size_t kHeader = 4;

PacketWriter::PacketWriter(uint16_t aOpcode) {
  U16(aOpcode);
  U16(0);
}

PacketWriter& PacketWriter::U8(uint8_t aValue) {
  mBytes.AppendElement(aValue);
  return *this;
}

PacketWriter& PacketWriter::U16(uint16_t aValue) {
  uint8_t bytes[2];
  LittleEndian::writeUint16(bytes, aValue);
  mBytes.AppendElements(bytes, sizeof(bytes));
  return *this;
}

PacketWriter& PacketWriter::U32(uint32_t aValue) {
  uint8_t bytes[4];
  LittleEndian::writeUint32(bytes, aValue);
  mBytes.AppendElements(bytes, sizeof(bytes));
  return *this;
}

PacketWriter& PacketWriter::U64(uint64_t aValue) {
  uint8_t bytes[8];
  LittleEndian::writeUint64(bytes, aValue);
  mBytes.AppendElements(bytes, sizeof(bytes));
  return *this;
}

PacketWriter& PacketWriter::I32(int32_t aValue) {
  uint8_t bytes[4];
  LittleEndian::writeInt32(bytes, aValue);
  mBytes.AppendElements(bytes, sizeof(bytes));
  return *this;
}

PacketWriter& PacketWriter::F32(float aValue) {
  uint32_t bits;
  memcpy(&bits, &aValue, sizeof(bits));
  return U32(bits);
}

PacketWriter& PacketWriter::F64(double aValue) {
  uint64_t bits;
  memcpy(&bits, &aValue, sizeof(bits));
  return U64(bits);
}

PacketWriter& PacketWriter::Flag(bool aValue) { return U8(aValue ? 1 : 0); }

PacketWriter& PacketWriter::Str(const nsACString& aValue) {
  U32(aValue.Length());
  mBytes.AppendElements(
      reinterpret_cast<const uint8_t*>(aValue.BeginReading()),
      aValue.Length());
  return *this;
}

PacketWriter& PacketWriter::Strs(const nsTArray<nsCString>& aValues) {
  U32(aValues.Length());
  for (const nsCString& value : aValues) {
    Str(value);
  }
  return *this;
}

PacketWriter& PacketWriter::Rect(const DeviceRect& aRect) {
  return I32(aRect.mX).I32(aRect.mY).I32(aRect.mWidth).I32(aRect.mHeight);
}

PacketWriter& PacketWriter::Img(const Image& aImage) {
  return U32(aImage.mWidth)
      .U32(aImage.mHeight)
      .I32(aImage.mHotspotX)
      .I32(aImage.mHotspotY);
}

PacketWriter& PacketWriter::Fd(int aFd) {
  mFds.AppendElement(aFd);
  LittleEndian::writeUint16(mBytes.Elements() + 2, uint16_t(mFds.Length()));
  return *this;
}

bool PacketWriter::Send(int aSocket) const {
  if (mBytes.Length() > kMaxPacket || mFds.Length() > kMaxPacketFds) {
    NS_WARNING("Dropping a Rikka packet beyond the wire limits");
    return false;
  }
  struct iovec vector = {const_cast<uint8_t*>(mBytes.Elements()),
                         mBytes.Length()};
  struct msghdr message = {};
  message.msg_iov = &vector;
  message.msg_iovlen = 1;

  alignas(struct cmsghdr) char control[CMSG_SPACE(sizeof(int) * kMaxPacketFds)];
  if (!mFds.IsEmpty()) {
    size_t length = sizeof(int) * mFds.Length();
    message.msg_control = control;
    message.msg_controllen = CMSG_SPACE(length);
    struct cmsghdr* header = CMSG_FIRSTHDR(&message);
    header->cmsg_level = SOL_SOCKET;
    header->cmsg_type = SCM_RIGHTS;
    header->cmsg_len = CMSG_LEN(length);
    memcpy(CMSG_DATA(header), mFds.Elements(), length);
  }

  for (;;) {
    ssize_t sent = sendmsg(aSocket, &message, MSG_NOSIGNAL);
    if (sent >= 0) {
      return true;
    }
    if (errno != EINTR) {
      return false;
    }
  }
}

PacketReader::PacketReader(nsTArray<uint8_t>&& aBytes,
                           nsTArray<UniqueFileHandle>&& aFds, uint16_t aOpcode)
    : mBytes(std::move(aBytes)),
      mFds(std::move(aFds)),
      mCursor(kHeader),
      mOpcode(aOpcode) {}

PacketReader::Receipt PacketReader::Receive(int aSocket,
                                            Maybe<PacketReader>& aPacket) {
  uint8_t buffer[kMaxPacket];
  struct iovec vector = {buffer, sizeof(buffer)};
  struct msghdr message = {};
  message.msg_iov = &vector;
  message.msg_iovlen = 1;
  alignas(struct cmsghdr) char control[CMSG_SPACE(sizeof(int) * kMaxPacketFds)];
  message.msg_control = control;
  message.msg_controllen = sizeof(control);

  ssize_t received;
  for (;;) {
    received = recvmsg(aSocket, &message, MSG_CMSG_CLOEXEC);
    if (received >= 0 || errno != EINTR) {
      break;
    }
  }
  if (received < 0) {
    return Receipt::Failed;
  }

  nsTArray<UniqueFileHandle> fds;
  for (struct cmsghdr* header = CMSG_FIRSTHDR(&message); header;
       header = CMSG_NXTHDR(&message, header)) {
    if (header->cmsg_level != SOL_SOCKET || header->cmsg_type != SCM_RIGHTS) {
      continue;
    }
    size_t count = (header->cmsg_len - CMSG_LEN(0)) / sizeof(int);
    const int* raw = reinterpret_cast<const int*>(CMSG_DATA(header));
    for (size_t index = 0; index < count; index++) {
      int fd;
      memcpy(&fd, raw + index, sizeof(fd));
      fds.AppendElement(UniqueFileHandle(fd));
    }
  }
  if (message.msg_flags & (MSG_TRUNC | MSG_CTRUNC)) {
    return Receipt::Failed;
  }
  if (received == 0 && fds.IsEmpty()) {
    return Receipt::Closed;
  }
  if (size_t(received) < kHeader) {
    return Receipt::Failed;
  }
  uint16_t opcode = LittleEndian::readUint16(buffer);
  uint16_t announced = LittleEndian::readUint16(buffer + 2);
  if (announced != fds.Length()) {
    return Receipt::Failed;
  }
  nsTArray<uint8_t> bytes;
  bytes.AppendElements(buffer, size_t(received));
  aPacket.emplace(PacketReader(std::move(bytes), std::move(fds), opcode));
  return Receipt::Packet;
}

bool PacketReader::Take(void* aOut, size_t aLength) {
  if (mBytes.Length() - mCursor < aLength) {
    return false;
  }
  memcpy(aOut, mBytes.Elements() + mCursor, aLength);
  mCursor += aLength;
  return true;
}

bool PacketReader::U8(uint8_t* aValue) { return Take(aValue, 1); }

bool PacketReader::U16(uint16_t* aValue) {
  uint8_t bytes[2];
  if (!Take(bytes, sizeof(bytes))) {
    return false;
  }
  *aValue = LittleEndian::readUint16(bytes);
  return true;
}

bool PacketReader::U32(uint32_t* aValue) {
  uint8_t bytes[4];
  if (!Take(bytes, sizeof(bytes))) {
    return false;
  }
  *aValue = LittleEndian::readUint32(bytes);
  return true;
}

bool PacketReader::U64(uint64_t* aValue) {
  uint8_t bytes[8];
  if (!Take(bytes, sizeof(bytes))) {
    return false;
  }
  *aValue = LittleEndian::readUint64(bytes);
  return true;
}

bool PacketReader::I32(int32_t* aValue) {
  uint8_t bytes[4];
  if (!Take(bytes, sizeof(bytes))) {
    return false;
  }
  *aValue = LittleEndian::readInt32(bytes);
  return true;
}

bool PacketReader::F32(float* aValue) {
  uint32_t bits;
  if (!U32(&bits)) {
    return false;
  }
  memcpy(aValue, &bits, sizeof(bits));
  return true;
}

bool PacketReader::F64(double* aValue) {
  uint64_t bits;
  if (!U64(&bits)) {
    return false;
  }
  memcpy(aValue, &bits, sizeof(bits));
  return true;
}

bool PacketReader::Flag(bool* aValue) {
  uint8_t raw;
  if (!U8(&raw) || raw > 1) {
    return false;
  }
  *aValue = raw == 1;
  return true;
}

bool PacketReader::Str(nsCString* aValue) {
  uint32_t length;
  if (!U32(&length) || mBytes.Length() - mCursor < length) {
    return false;
  }
  aValue->Assign(reinterpret_cast<const char*>(mBytes.Elements() + mCursor),
                 length);
  mCursor += length;
  return IsUtf8(Span<const char>(aValue->BeginReading(), aValue->Length()));
}

bool PacketReader::Strs(nsTArray<nsCString>* aValues) {
  uint32_t count;
  if (!U32(&count) || count > mBytes.Length() - mCursor) {
    return false;
  }
  for (uint32_t index = 0; index < count; index++) {
    nsCString value;
    if (!Str(&value)) {
      return false;
    }
    aValues->AppendElement(std::move(value));
  }
  return true;
}

bool PacketReader::Fd(UniqueFileHandle* aFd) {
  if (mNextFd >= mFds.Length()) {
    return false;
  }
  *aFd = std::move(mFds[mNextFd++]);
  return true;
}

bool PacketReader::Finish() const {
  return mCursor == mBytes.Length() && mNextFd == mFds.Length();
}

bool MakeSocketPair(UniqueFileHandle* aOurs, UniqueFileHandle* aTheirs) {
  int pair[2];
  if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair) < 0) {
    return false;
  }
  *aOurs = UniqueFileHandle(pair[0]);
  *aTheirs = UniqueFileHandle(pair[1]);
  return true;
}

}  // namespace mozilla::rikka

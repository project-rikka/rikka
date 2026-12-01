/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_Embedding_h
#define mozilla_rikka_Embedding_h

#include "Units.h"
#include "Wire.h"
#include "mozilla/Mutex.h"
#include "nsCOMPtr.h"
#include "nsIThread.h"
#include "nsISupportsImpl.h"
#include "nsTHashMap.h"

class nsIClipboard;
class nsIDragService;
class nsIWidget;

namespace mozilla::rikka {

class RikkaWidget;
class RikkaVsyncSource;

struct ViewOpening {
  uint32_t mId = 0;
  uint32_t mWidth = 0;
  uint32_t mHeight = 0;
  double mScale = 1.0;
};

bool IsEmbedding();

const char* RenderNode();

already_AddRefed<nsIWidget> CreateTopLevelWidget();

already_AddRefed<nsIClipboard> CreateClipboard();

already_AddRefed<nsIDragService> GetDragService();

class MOZ_RAII AutoViewOpening final {
 public:
  explicit AutoViewOpening(const ViewOpening& aOpening);
  ~AutoViewOpening();
};

class Display final {
 public:
  NS_INLINE_DECL_THREADSAFE_REFCOUNTING(Display)

  static Display* Get();

  void Send(const PacketWriter& aPacket);

  void AddWidget(uint32_t aView, RikkaWidget* aWidget);
  void RemoveWidget(uint32_t aView);
  void AddVsync(uint32_t aView, RikkaVsyncSource* aSource);
  void RemoveVsync(uint32_t aView);
  void ViewGeometry(uint32_t aView, const LayoutDeviceIntSize& aSize,
                    double aScale);

 private:
  explicit Display(UniqueFileHandle aSocket);
  ~Display();

  void Start();
  void Shutdown();
  void Read();
  void Handle(PacketReader&& aPacket);
  bool Frame(PacketReader& aPacket);
  void RefreshScreens();

  UniqueFileHandle mSocket;
  Mutex mSendLock MOZ_UNANNOTATED;
  Mutex mVsyncLock;
  nsTHashMap<uint32_t, RefPtr<RikkaVsyncSource>> mVsync
      MOZ_GUARDED_BY(mVsyncLock);
  nsTHashMap<uint32_t, RikkaWidget*> mWidgets;
  struct Geometry {
    LayoutDeviceIntSize mSize;
    double mScale = 1.0;
  };
  nsTHashMap<uint32_t, Geometry> mGeometries;
  nsCOMPtr<nsIThread> mReader;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_Embedding_h

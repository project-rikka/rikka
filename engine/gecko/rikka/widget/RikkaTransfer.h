/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RikkaTransfer_h
#define mozilla_rikka_RikkaTransfer_h

#include "mozilla/TimeStamp.h"
#include "mozilla/UniquePtrExtensions.h"
#include "nsCOMPtr.h"
#include "nsString.h"
#include "nsTArray.h"

class nsISupports;
class nsITransferable;

namespace mozilla {
namespace gfx {
class DataSourceSurface;
}  // namespace gfx

namespace rikka {

constexpr size_t kTransferLimit = 64 * 1024 * 1024;
constexpr const char* kUriList = "text/uri-list";

void ExportedMimes(nsITransferable* aTransferable, nsTArray<nsCString>& aMimes);

bool ExportData(nsITransferable* aTransferable, const nsACString& aMime,
                nsTArray<uint8_t>& aData);

bool PickMime(const nsTArray<nsCString>& aOffered, const nsACString& aFlavor,
              nsCString& aMime);

already_AddRefed<nsISupports> ImportData(const nsACString& aFlavor,
                                         const nsACString& aMime,
                                         const nsTArray<uint8_t>& aData,
                                         uint32_t aItem);

uint32_t FileCount(const nsTArray<uint8_t>& aUriList);

bool ReadAll(int aFd, TimeDuration aPatience, nsTArray<uint8_t>& aData);

void WriteAllInBackground(UniqueFileHandle aFd, nsTArray<uint8_t>&& aData);

bool MakePipe(UniqueFileHandle* aRead, UniqueFileHandle* aWrite);

UniqueFileHandle PixelsToMemfd(gfx::DataSourceSurface* aSurface,
                               const char* aName);

}  // namespace rikka
}  // namespace mozilla

#endif  // mozilla_rikka_RikkaTransfer_h

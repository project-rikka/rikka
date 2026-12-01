/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RikkaTransfer.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <unistd.h>

#include "imgIContainer.h"
#include "imgITools.h"
#include "mozilla/Span.h"
#include "mozilla/gfx/2D.h"
#include "nsCharSeparatedTokenizer.h"
#include "nsComponentManagerUtils.h"
#include "nsIFile.h"
#include "nsIInputStream.h"
#include "nsISupportsPrimitives.h"
#include "nsITransferable.h"
#include "nsNetUtil.h"
#include "nsPrimitiveHelpers.h"
#include "nsStreamUtils.h"
#include "nsStringStream.h"
#include "nsThreadUtils.h"

namespace mozilla::rikka {

namespace {

constexpr const char* kTextTypes[] = {"text/plain;charset=utf-8", "text/plain",
                                      "UTF8_STRING", "STRING", "TEXT"};
constexpr const char* kFileScheme = "file://";
constexpr size_t kChunk = 64 * 1024;

bool IsTextType(const nsACString& aMime) {
  for (const char* type : kTextTypes) {
    if (aMime.EqualsASCII(type)) {
      return true;
    }
  }
  return false;
}

bool IsImageFlavor(const nsACString& aFlavor) {
  return aFlavor.EqualsLiteral(kPNGImageMime) ||
         aFlavor.EqualsLiteral(kJPEGImageMime) ||
         aFlavor.EqualsLiteral(kJPGImageMime) ||
         aFlavor.EqualsLiteral(kGIFImageMime);
}

void AppendUnique(nsTArray<nsCString>& aMimes, const nsACString& aMime) {
  if (!aMimes.Contains(aMime)) {
    aMimes.AppendElement(aMime);
  }
}

bool StringData(nsITransferable* aTransferable, const char* aFlavor,
                nsAString& aString) {
  nsCOMPtr<nsISupports> data;
  if (NS_FAILED(aTransferable->GetTransferData(aFlavor, getter_AddRefs(data)))) {
    return false;
  }
  nsCOMPtr<nsISupportsString> string = do_QueryInterface(data);
  return string && NS_SUCCEEDED(string->GetData(aString));
}

void AppendUtf8(nsTArray<uint8_t>& aData, const nsACString& aText) {
  aData.AppendElements(reinterpret_cast<const uint8_t*>(aText.BeginReading()),
                       aText.Length());
}

bool ConsumeStream(nsIInputStream* aStream, nsTArray<uint8_t>& aData) {
  nsCString bytes;
  if (!aStream ||
      NS_FAILED(NS_ConsumeStream(aStream, kTransferLimit, bytes))) {
    return false;
  }
  AppendUtf8(aData, bytes);
  return true;
}

bool PngData(nsITransferable* aTransferable, nsTArray<uint8_t>& aData) {
  nsCOMPtr<nsISupports> data;
  if (NS_SUCCEEDED(aTransferable->GetTransferData(kNativeImageMime,
                                                  getter_AddRefs(data)))) {
    nsCOMPtr<imgIContainer> image = do_QueryInterface(data);
    nsCOMPtr<imgITools> tools = do_CreateInstance("@mozilla.org/image/tools;1");
    nsCOMPtr<nsIInputStream> stream;
    if (image && tools &&
        NS_SUCCEEDED(tools->EncodeImage(image, nsLiteralCString(kPNGImageMime),
                                        u""_ns, getter_AddRefs(stream)))) {
      return ConsumeStream(stream, aData);
    }
  }
  if (NS_SUCCEEDED(aTransferable->GetTransferData(kPNGImageMime,
                                                  getter_AddRefs(data)))) {
    nsCOMPtr<nsIInputStream> stream = do_QueryInterface(data);
    return ConsumeStream(stream, aData);
  }
  return false;
}

bool UriListData(nsITransferable* aTransferable, nsTArray<uint8_t>& aData) {
  nsCOMPtr<nsISupports> data;
  if (NS_SUCCEEDED(
          aTransferable->GetTransferData(kFileMime, getter_AddRefs(data)))) {
    nsCOMPtr<nsIFile> file = do_QueryInterface(data);
    nsAutoCString spec;
    if (file && NS_SUCCEEDED(NS_GetURLSpecFromFile(file, spec))) {
      AppendUtf8(aData, spec);
      AppendUtf8(aData, "\r\n"_ns);
      return true;
    }
  }
  nsAutoString url;
  if (!StringData(aTransferable, kURLMime, url)) {
    return false;
  }
  int32_t newline = url.FindChar('\n');
  if (newline >= 0) {
    url.Truncate(newline);
  }
  AppendUtf8(aData, NS_ConvertUTF16toUTF8(url));
  AppendUtf8(aData, "\r\n"_ns);
  return true;
}

void UriLines(const nsTArray<uint8_t>& aData, nsTArray<nsCString>& aUris) {
  nsDependentCSubstring text(reinterpret_cast<const char*>(aData.Elements()),
                             aData.Length());
  for (const nsACString& line : text.Split('\n')) {
    nsAutoCString uri(line);
    uri.Trim(" \r\t");
    if (!uri.IsEmpty() && uri.First() != '#') {
      aUris.AppendElement(uri);
    }
  }
}

already_AddRefed<nsISupports> StringPrimitive(const nsACString& aFlavor,
                                              const nsAString& aText) {
  nsCOMPtr<nsISupports> primitive;
  nsPrimitiveHelpers::CreatePrimitiveForData(
      aFlavor, aText.BeginReading(), aText.Length() * sizeof(char16_t),
      getter_AddRefs(primitive));
  return primitive.forget();
}

}  // namespace

void ExportedMimes(nsITransferable* aTransferable,
                   nsTArray<nsCString>& aMimes) {
  nsTArray<nsCString> flavors;
  if (NS_FAILED(aTransferable->FlavorsTransferableCanExport(flavors))) {
    return;
  }
  for (const nsCString& flavor : flavors) {
    if (flavor.EqualsLiteral(kTextMime)) {
      for (const char* type : kTextTypes) {
        AppendUnique(aMimes, nsDependentCString(type));
      }
    } else if (flavor.EqualsLiteral(kHTMLMime)) {
      AppendUnique(aMimes, flavor);
    } else if (flavor.EqualsLiteral(kFileMime) ||
               flavor.EqualsLiteral(kURLMime)) {
      AppendUnique(aMimes, nsDependentCString(kUriList));
    } else if (flavor.EqualsLiteral(kNativeImageMime) ||
               flavor.EqualsLiteral(kPNGImageMime)) {
      AppendUnique(aMimes, nsLiteralCString(kPNGImageMime));
    }
  }
}

bool ExportData(nsITransferable* aTransferable, const nsACString& aMime,
                nsTArray<uint8_t>& aData) {
  if (IsTextType(aMime) || aMime.EqualsLiteral(kHTMLMime)) {
    nsAutoString text;
    if (!StringData(aTransferable,
                    IsTextType(aMime) ? kTextMime : kHTMLMime, text)) {
      return false;
    }
    AppendUtf8(aData, NS_ConvertUTF16toUTF8(text));
    return true;
  }
  if (aMime.EqualsASCII(kUriList)) {
    return UriListData(aTransferable, aData);
  }
  if (aMime.EqualsLiteral(kPNGImageMime)) {
    return PngData(aTransferable, aData);
  }
  return false;
}

bool PickMime(const nsTArray<nsCString>& aOffered, const nsACString& aFlavor,
              nsCString& aMime) {
  if (aFlavor.EqualsLiteral(kTextMime)) {
    for (const char* type : kTextTypes) {
      if (aOffered.Contains(nsDependentCString(type))) {
        aMime.Assign(type);
        return true;
      }
    }
    return false;
  }
  if (aFlavor.EqualsLiteral(kURLMime) || aFlavor.EqualsLiteral(kFileMime)) {
    if (aOffered.Contains(nsDependentCString(kUriList))) {
      aMime.Assign(kUriList);
      return true;
    }
    return false;
  }
  if (aFlavor.EqualsLiteral(kHTMLMime) || IsImageFlavor(aFlavor)) {
    if (aOffered.Contains(aFlavor)) {
      aMime.Assign(aFlavor);
      return true;
    }
  }
  return false;
}

already_AddRefed<nsISupports> ImportData(const nsACString& aFlavor,
                                         const nsACString& aMime,
                                         const nsTArray<uint8_t>& aData,
                                         uint32_t aItem) {
  nsDependentCSubstring utf8(reinterpret_cast<const char*>(aData.Elements()),
                             aData.Length());
  if (aFlavor.EqualsLiteral(kTextMime) || aFlavor.EqualsLiteral(kHTMLMime)) {
    return StringPrimitive(aFlavor, NS_ConvertUTF8toUTF16(utf8));
  }
  if (aFlavor.EqualsLiteral(kURLMime) || aFlavor.EqualsLiteral(kFileMime)) {
    nsTArray<nsCString> uris;
    UriLines(aData, uris);
    if (aFlavor.EqualsLiteral(kURLMime)) {
      if (aItem >= uris.Length()) {
        return nullptr;
      }
      NS_ConvertUTF8toUTF16 uri(uris[aItem]);
      return StringPrimitive(aFlavor, uri + u"\n"_ns + uri);
    }
    uint32_t index = 0;
    for (const nsCString& uri : uris) {
      if (!StringBeginsWith(uri, nsDependentCString(kFileScheme))) {
        continue;
      }
      if (index++ != aItem) {
        continue;
      }
      nsCOMPtr<nsIFile> file;
      if (NS_FAILED(NS_GetFileFromURLSpec(uri, getter_AddRefs(file)))) {
        return nullptr;
      }
      return file.forget();
    }
    return nullptr;
  }
  if (IsImageFlavor(aFlavor) && aMime.Equals(aFlavor)) {
    nsCOMPtr<nsIInputStream> stream;
    if (NS_FAILED(NS_NewByteInputStream(
            getter_AddRefs(stream),
            Span(reinterpret_cast<const char*>(aData.Elements()),
                 aData.Length()),
            NS_ASSIGNMENT_COPY))) {
      return nullptr;
    }
    return stream.forget();
  }
  return nullptr;
}

uint32_t FileCount(const nsTArray<uint8_t>& aUriList) {
  nsTArray<nsCString> uris;
  UriLines(aUriList, uris);
  uint32_t count = 0;
  for (const nsCString& uri : uris) {
    if (StringBeginsWith(uri, nsDependentCString(kFileScheme))) {
      count++;
    }
  }
  return count;
}

bool ReadAll(int aFd, TimeDuration aPatience, nsTArray<uint8_t>& aData) {
  const TimeStamp deadline = TimeStamp::Now() + aPatience;
  uint8_t chunk[kChunk];
  for (;;) {
    const TimeDuration remaining = deadline - TimeStamp::Now();
    if (remaining <= TimeDuration()) {
      return false;
    }
    struct pollfd watched = {aFd, POLLIN, 0};
    int ready = poll(&watched, 1, int(remaining.ToMilliseconds()) + 1);
    if (ready < 0) {
      if (errno == EINTR) {
        continue;
      }
      return false;
    }
    if (ready == 0) {
      continue;
    }
    ssize_t count = read(aFd, chunk, sizeof(chunk));
    if (count == 0) {
      return true;
    }
    if (count < 0) {
      if (errno == EINTR || errno == EAGAIN) {
        continue;
      }
      return false;
    }
    if (aData.Length() + size_t(count) > kTransferLimit) {
      return false;
    }
    aData.AppendElements(chunk, size_t(count));
  }
}

void WriteAllInBackground(UniqueFileHandle aFd, nsTArray<uint8_t>&& aData) {
  NS_DispatchBackgroundTask(
      NS_NewRunnableFunction(
          "rikka::WriteAllInBackground",
          [fd = std::move(aFd), data = std::move(aData)]() {
            size_t written = 0;
            while (written < data.Length()) {
              ssize_t count = write(fd.get(), data.Elements() + written,
                                    data.Length() - written);
              if (count < 0) {
                if (errno == EINTR) {
                  continue;
                }
                return;
              }
              written += size_t(count);
            }
          }),
      NS_DISPATCH_EVENT_MAY_BLOCK);
}

UniqueFileHandle PixelsToMemfd(gfx::DataSourceSurface* aSurface,
                               const char* aName) {
  if (!aSurface || (aSurface->GetFormat() != gfx::SurfaceFormat::B8G8R8A8 &&
                    aSurface->GetFormat() != gfx::SurfaceFormat::B8G8R8X8)) {
    return nullptr;
  }
  gfx::DataSourceSurface::ScopedMap map(aSurface,
                                        gfx::DataSourceSurface::READ);
  if (!map.IsMapped()) {
    return nullptr;
  }
  const gfx::IntSize size = aSurface->GetSize();
  const size_t row = size_t(size.width) * 4;
  UniqueFileHandle memory(memfd_create(aName, MFD_CLOEXEC));
  if (!memory || ftruncate(memory.get(), off_t(row * size.height)) != 0) {
    return nullptr;
  }
  for (int32_t y = 0; y < size.height; y++) {
    if (pwrite(memory.get(), map.GetData() + y * map.GetStride(), row,
               off_t(row * y)) != ssize_t(row)) {
      return nullptr;
    }
  }
  return memory;
}

bool MakePipe(UniqueFileHandle* aRead, UniqueFileHandle* aWrite) {
  int fds[2];
  if (pipe2(fds, O_CLOEXEC) < 0) {
    return false;
  }
  *aRead = UniqueFileHandle(fds[0]);
  *aWrite = UniqueFileHandle(fds[1]);
  return true;
}

}  // namespace mozilla::rikka

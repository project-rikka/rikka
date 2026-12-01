/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "RenderCompositorRikka.h"

#include <unistd.h>

#include <algorithm>
#include <memory>

#include "DMABufDevice.h"
#include "GLContext.h"
#include "GLContextEGL.h"
#include "GLLibraryEGL.h"
#include "RikkaCompositorWidget.h"
#include "mozilla/StaticPrefs_gfx.h"
#include "mozilla/UniquePtr.h"
#include "mozilla/gfx/Logging.h"
#include "mozilla/gfx/gfxVars.h"
#include "mozilla/webrender/RenderThread.h"

namespace mozilla::rikka {

namespace {

constexpr uint32_t kFormatArgb8888 = 0x34325241;
constexpr uint32_t kFormatXrgb8888 = 0x34325258;
constexpr uint64_t kModifierLinear = 0;
constexpr uint64_t kModifierInvalid = (1ULL << 56) - 1;
constexpr size_t kBufferCount = 3;
constexpr int32_t kMaxModifiers = 64;
constexpr double kFormatsPatienceMs = 2000.0;
constexpr double kAcquirePatienceMs = 100.0;

const std::shared_ptr<gl::EglDisplay>& DisplayOf(gl::GLContext* aGL) {
  return gl::GLContextEGL::Cast(aGL)->mEgl;
}

}  // namespace

UniquePtr<wr::RenderCompositor> RenderCompositorRikka::Create(
    const RefPtr<widget::CompositorWidget>& aWidget, nsACString& aError) {
  RikkaCompositorWidget* rikkaWidget = aWidget->AsRikka();
  if (!rikkaWidget || !rikkaWidget->Surface() || !gfx::gfxVars::UseEGL()) {
    aError.Assign("RcRikka(no surface)"_ns);
    return nullptr;
  }
  RefPtr<gl::GLContext> gl = wr::RenderThread::Get()->SingletonGL(aError);
  if (!gl) {
    aError.Append("(RcRikka)"_ns);
    return nullptr;
  }
  const auto& egl = DisplayOf(gl);
  if (!egl->IsExtensionSupported(gl::EGLExtension::EXT_image_dma_buf_import) ||
      !widget::GbmLib::IsAvailable()) {
    aError.Assign("RcRikka(no dmabuf import)"_ns);
    return nullptr;
  }
  auto compositor = std::make_unique<RenderCompositorRikka>(
      aWidget, std::move(gl), rikkaWidget->Surface());
  if (!compositor->ChooseFormat()) {
    aError.Assign("RcRikka(no shared format)"_ns);
    return nullptr;
  }
  return compositor;
}

RenderCompositorRikka::RenderCompositorRikka(
    const RefPtr<widget::CompositorWidget>& aWidget,
    RefPtr<gl::GLContext>&& aGL, RikkaSurface* aSurface)
    : RenderCompositor(aWidget), mGL(std::move(aGL)), mSurface(aSurface) {}

RenderCompositorRikka::~RenderCompositorRikka() { ReleaseBuffers(); }

bool RenderCompositorRikka::ChooseFormat() {
  Maybe<SurfaceFormats> formats = mSurface->WaitForFormats(
      TimeDuration::FromMilliseconds(kFormatsPatienceMs));
  if (!formats) {
    return false;
  }
  const auto& egl = DisplayOf(mGL);
  for (uint32_t fourcc : {kFormatArgb8888, kFormatXrgb8888}) {
    nsTArray<uint64_t> hostModifiers;
    for (const SurfaceFormat& format : formats->mFormats) {
      if (format.mFourcc == fourcc) {
        hostModifiers.AppendElement(format.mModifier);
      }
    }
    if (hostModifiers.IsEmpty()) {
      continue;
    }
    nsTArray<uint64_t> usable;
    if (egl->IsExtensionSupported(
            gl::EGLExtension::EXT_image_dma_buf_import_modifiers)) {
      uint64_t modifiers[kMaxModifiers];
      EGLBoolean externalOnly[kMaxModifiers];
      EGLint count = 0;
      if (egl->mLib->fQueryDmaBufModifiersEXT(egl->mDisplay, EGLint(fourcc),
                                              kMaxModifiers, modifiers,
                                              externalOnly, &count)) {
        for (EGLint index = 0; index < count; index++) {
          if (!externalOnly[index] &&
              hostModifiers.Contains(modifiers[index])) {
            usable.AppendElement(modifiers[index]);
          }
        }
      }
    } else {
      usable = hostModifiers.Clone();
    }
    if (usable.IsEmpty() && hostModifiers.Contains(kModifierLinear)) {
      usable.AppendElement(kModifierLinear);
    }
    if (!usable.IsEmpty()) {
      mFourcc = Some(fourcc);
      mModifiers = std::move(usable);
      return true;
    }
  }
  return false;
}

bool RenderCompositorRikka::MakeCurrent() {
  gl::GLContextEGL::Cast(mGL)->SetEGLSurfaceOverride(nullptr);
  return mGL->MakeCurrent();
}

LayoutDeviceIntSize RenderCompositorRikka::GetBufferSize() {
  return mWidget->GetClientSize();
}

bool RenderCompositorRikka::UseWindowPartialPresent() {
  return gfx::gfxVars::WebRenderMaxPartialPresentRects() > 0;
}

uint32_t RenderCompositorRikka::GetMaxPartialPresentRects() {
  return gfx::gfxVars::WebRenderMaxPartialPresentRects();
}

size_t RenderCompositorRikka::GetBufferAge() const {
  if (!StaticPrefs::
          gfx_webrender_allow_partial_present_buffer_age_AtStartup()) {
    return 0;
  }
  return mBufferAge;
}

bool RenderCompositorRikka::AllocateBuffer(Buffer& aBuffer,
                                           const gfx::IntSize& aSize) {
  widget::DMABufDeviceLock device;
  gbm_device* gbm = device.GetGBMDevice();
  if (!gbm) {
    return false;
  }
  aBuffer.mBo = widget::GbmLib::CreateWithModifiers(
      gbm, uint32_t(aSize.width), uint32_t(aSize.height), *mFourcc,
      mModifiers.Elements(), mModifiers.Length());
  if (!aBuffer.mBo) {
    return false;
  }
  const uint64_t modifier = widget::GbmLib::GetModifier(aBuffer.mBo);
  const int planeCount = widget::GbmLib::GetPlaneCount(aBuffer.mBo);
  if (planeCount < 1 || planeCount > 4) {
    return false;
  }
  nsTArray<UniqueFileHandle> fds;
  nsTArray<SurfacePlane> planes;
  for (int plane = 0; plane < planeCount; plane++) {
    const uint32_t handle =
        widget::GbmLib::GetHandleForPlane(aBuffer.mBo, plane).u32;
    UniqueFileHandle fd(device.GetDMABufDevice()->GetDmabufFD(handle));
    if (!fd) {
      return false;
    }
    planes.AppendElement(
        SurfacePlane{fd.get(), widget::GbmLib::GetOffset(aBuffer.mBo, plane),
                     widget::GbmLib::GetStrideForPlane(aBuffer.mBo, plane)});
    fds.AppendElement(std::move(fd));
  }

  nsTArray<EGLint> attribs;
  const EGLint header[] = {LOCAL_EGL_WIDTH,  aSize.width,
                           LOCAL_EGL_HEIGHT, aSize.height,
                           LOCAL_EGL_LINUX_DRM_FOURCC_EXT, EGLint(*mFourcc)};
  attribs.AppendElements(header, std::size(header));
  static const EGLint kPlaneAttribs[4][5] = {
      {LOCAL_EGL_DMA_BUF_PLANE0_FD_EXT, LOCAL_EGL_DMA_BUF_PLANE0_OFFSET_EXT,
       LOCAL_EGL_DMA_BUF_PLANE0_PITCH_EXT,
       LOCAL_EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,
       LOCAL_EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT},
      {LOCAL_EGL_DMA_BUF_PLANE1_FD_EXT, LOCAL_EGL_DMA_BUF_PLANE1_OFFSET_EXT,
       LOCAL_EGL_DMA_BUF_PLANE1_PITCH_EXT,
       LOCAL_EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT,
       LOCAL_EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT},
      {LOCAL_EGL_DMA_BUF_PLANE2_FD_EXT, LOCAL_EGL_DMA_BUF_PLANE2_OFFSET_EXT,
       LOCAL_EGL_DMA_BUF_PLANE2_PITCH_EXT,
       LOCAL_EGL_DMA_BUF_PLANE2_MODIFIER_LO_EXT,
       LOCAL_EGL_DMA_BUF_PLANE2_MODIFIER_HI_EXT},
      {LOCAL_EGL_DMA_BUF_PLANE3_FD_EXT, LOCAL_EGL_DMA_BUF_PLANE3_OFFSET_EXT,
       LOCAL_EGL_DMA_BUF_PLANE3_PITCH_EXT,
       LOCAL_EGL_DMA_BUF_PLANE3_MODIFIER_LO_EXT,
       LOCAL_EGL_DMA_BUF_PLANE3_MODIFIER_HI_EXT}};
  for (int plane = 0; plane < planeCount; plane++) {
    const EGLint layout[] = {kPlaneAttribs[plane][0],
                             planes[plane].mFd,
                             kPlaneAttribs[plane][1],
                             EGLint(planes[plane].mOffset),
                             kPlaneAttribs[plane][2],
                             EGLint(planes[plane].mStride)};
    attribs.AppendElements(layout, std::size(layout));
    if (modifier != kModifierInvalid) {
      const EGLint modifiers[] = {
          kPlaneAttribs[plane][3], EGLint(modifier & 0xFFFFFFFF),
          kPlaneAttribs[plane][4], EGLint(modifier >> 32)};
      attribs.AppendElements(modifiers, std::size(modifiers));
    }
  }
  attribs.AppendElement(LOCAL_EGL_NONE);

  const auto& egl = DisplayOf(mGL);
  aBuffer.mImage = egl->fCreateImage(nullptr, LOCAL_EGL_LINUX_DMA_BUF_EXT,
                                     nullptr, attribs.Elements());
  if (!aBuffer.mImage) {
    return false;
  }
  mGL->fGenTextures(1, &aBuffer.mTexture);
  mGL->fBindTexture(LOCAL_GL_TEXTURE_2D, aBuffer.mTexture);
  mGL->fTexParameteri(LOCAL_GL_TEXTURE_2D, LOCAL_GL_TEXTURE_MIN_FILTER,
                      LOCAL_GL_LINEAR);
  mGL->fTexParameteri(LOCAL_GL_TEXTURE_2D, LOCAL_GL_TEXTURE_MAG_FILTER,
                      LOCAL_GL_LINEAR);
  mGL->fEGLImageTargetTexture2D(LOCAL_GL_TEXTURE_2D, aBuffer.mImage);
  mGL->fBindTexture(LOCAL_GL_TEXTURE_2D, 0);

  mGL->fGenFramebuffers(1, &aBuffer.mFramebuffer);
  mGL->fBindFramebuffer(LOCAL_GL_FRAMEBUFFER, aBuffer.mFramebuffer);
  mGL->fFramebufferTexture2D(LOCAL_GL_FRAMEBUFFER, LOCAL_GL_COLOR_ATTACHMENT0,
                             LOCAL_GL_TEXTURE_2D, aBuffer.mTexture, 0);
  mGL->fFramebufferRenderbuffer(LOCAL_GL_FRAMEBUFFER,
                                LOCAL_GL_DEPTH_ATTACHMENT,
                                LOCAL_GL_RENDERBUFFER, mDepth);
  const GLenum status = mGL->fCheckFramebufferStatus(LOCAL_GL_FRAMEBUFFER);
  mGL->fBindFramebuffer(LOCAL_GL_FRAMEBUFFER, 0);
  if (status != LOCAL_GL_FRAMEBUFFER_COMPLETE) {
    gfxCriticalNote << "RenderCompositorRikka framebuffer incomplete "
                    << gfx::hexa(status);
    return false;
  }

  aBuffer.mId = mSurface->NewBufferId();
  return mSurface->AddDmabuf(aBuffer.mId, uint32_t(aSize.width),
                             uint32_t(aSize.height),
                             SurfaceFormat{*mFourcc, modifier}, planes);
}

bool RenderCompositorRikka::Allocate(const gfx::IntSize& aSize) {
  ReleaseBuffers();
  if (aSize.width <= 0 || aSize.height <= 0) {
    return false;
  }
  mGL->fGenRenderbuffers(1, &mDepth);
  mGL->fBindRenderbuffer(LOCAL_GL_RENDERBUFFER, mDepth);
  mGL->fRenderbufferStorage(LOCAL_GL_RENDERBUFFER,
                            LOCAL_GL_DEPTH_COMPONENT24, aSize.width,
                            aSize.height);
  mGL->fBindRenderbuffer(LOCAL_GL_RENDERBUFFER, 0);
  for (size_t index = 0; index < kBufferCount; index++) {
    Buffer& buffer = *mBuffers.AppendElement();
    if (!AllocateBuffer(buffer, aSize)) {
      ReleaseBuffers();
      return false;
    }
  }
  mSize = aSize;
  return true;
}

void RenderCompositorRikka::ReleaseBuffer(Buffer& aBuffer) {
  if (aBuffer.mFramebuffer) {
    mGL->fDeleteFramebuffers(1, &aBuffer.mFramebuffer);
  }
  if (aBuffer.mTexture) {
    mGL->fDeleteTextures(1, &aBuffer.mTexture);
  }
  if (aBuffer.mImage) {
    DisplayOf(mGL)->fDestroyImage(aBuffer.mImage);
  }
  if (aBuffer.mBo) {
    widget::GbmLib::Destroy(aBuffer.mBo);
  }
  if (aBuffer.mId) {
    mSurface->Destroy(aBuffer.mId);
  }
  aBuffer = Buffer();
}

void RenderCompositorRikka::ReleaseBuffers() {
  if (mBuffers.IsEmpty() && !mDepth) {
    return;
  }
  MakeCurrent();
  for (Buffer& buffer : mBuffers) {
    ReleaseBuffer(buffer);
  }
  mBuffers.Clear();
  if (mDepth) {
    mGL->fDeleteRenderbuffers(1, &mDepth);
    mDepth = 0;
  }
  mCurrent = nullptr;
  mSize = gfx::IntSize();
}

RenderCompositorRikka::Buffer* RenderCompositorRikka::Acquire() {
  Buffer* oldest = nullptr;
  for (Buffer& buffer : mBuffers) {
    if (!oldest || buffer.mFrame < oldest->mFrame) {
      oldest = &buffer;
    }
  }
  Buffer* chosen = nullptr;
  for (Buffer& buffer : mBuffers) {
    if (!mSurface->IsBusy(buffer.mId) &&
        (!chosen || buffer.mFrame < chosen->mFrame)) {
      chosen = &buffer;
    }
  }
  if (chosen) {
    return chosen;
  }
  if (oldest && mSurface->WaitForRelease(
                    oldest->mId,
                    TimeDuration::FromMilliseconds(kAcquirePatienceMs))) {
    return oldest;
  }
  return nullptr;
}

bool RenderCompositorRikka::BeginFrame() {
  if (!MakeCurrent()) {
    gfxCriticalNote << "RenderCompositorRikka failed to make GL current";
    return false;
  }
  if (mSurface->IsClosed()) {
    return false;
  }
  const LayoutDeviceIntSize client = GetBufferSize();
  const gfx::IntSize size(client.width, client.height);
  if (size != mSize || mBuffers.IsEmpty()) {
    if (!Allocate(size)) {
      gfxCriticalNote << "RenderCompositorRikka failed to allocate "
                      << size.width << "x" << size.height;
      return false;
    }
  }
  mCurrent = Acquire();
  if (!mCurrent) {
    return false;
  }
  mBufferAge = mCurrent->mFrame ? size_t(mFrameNumber + 1 - mCurrent->mFrame)
                                : 0;
  mGL->fBindFramebuffer(LOCAL_GL_FRAMEBUFFER, mCurrent->mFramebuffer);
  return true;
}

int RenderCompositorRikka::CreateFence() {
  const auto& egl = DisplayOf(mGL);
  if (!egl->IsExtensionSupported(
          gl::EGLExtension::ANDROID_native_fence_sync)) {
    mGL->fFinish();
    return -1;
  }
  EGLSync sync =
      egl->fCreateSyncKHR(LOCAL_EGL_SYNC_NATIVE_FENCE_ANDROID, nullptr);
  if (!sync) {
    mGL->fFinish();
    return -1;
  }
  mGL->fFlush();
  const int fence = egl->fDupNativeFenceFDANDROID(sync);
  egl->fDestroySync(sync);
  if (fence < 0) {
    mGL->fFinish();
  }
  return fence;
}

wr::RenderedFrameId RenderCompositorRikka::EndFrame(
    const nsTArray<wr::DeviceIntRect>& aDirtyRects) {
  const wr::RenderedFrameId frameId = GetNextRenderFrameId();
  Buffer* buffer = std::exchange(mCurrent, nullptr);
  if (!buffer) {
    return frameId;
  }
  nsTArray<DeviceRect> damage;
  for (const wr::DeviceIntRect& rect : aDirtyRects) {
    const int32_t left = std::clamp(rect.min.x, 0, mSize.width);
    const int32_t top = std::clamp(rect.min.y, 0, mSize.height);
    const int32_t right = std::clamp(rect.max.x, 0, mSize.width);
    const int32_t bottom = std::clamp(rect.max.y, 0, mSize.height);
    if (right > left && bottom > top) {
      damage.AppendElement(DeviceRect{left, top, right - left, bottom - top});
    }
  }
  if (damage.IsEmpty()) {
    damage.AppendElement(DeviceRect{0, 0, mSize.width, mSize.height});
  }
  UniqueFileHandle fence(CreateFence());
  int fenceFd = -1;
  if (fence) {
    fenceFd = fence.get();
  }
  mFrameNumber++;
  buffer->mFrame = mFrameNumber;
  mSurface->Present(buffer->mId, damage, fenceFd);
  mGL->fBindFramebuffer(LOCAL_GL_FRAMEBUFFER, 0);
  return frameId;
}

}  // namespace mozilla::rikka

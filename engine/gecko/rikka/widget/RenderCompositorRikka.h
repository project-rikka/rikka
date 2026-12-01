/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#ifndef mozilla_rikka_RenderCompositorRikka_h
#define mozilla_rikka_RenderCompositorRikka_h

#include "GLTypes.h"
#include "RikkaSurface.h"
#include "mozilla/webrender/RenderCompositor.h"

struct gbm_bo;

namespace mozilla::rikka {

class RenderCompositorRikka final : public wr::RenderCompositor {
 public:
  static UniquePtr<wr::RenderCompositor> Create(
      const RefPtr<widget::CompositorWidget>& aWidget, nsACString& aError);

  RenderCompositorRikka(const RefPtr<widget::CompositorWidget>& aWidget,
                        RefPtr<gl::GLContext>&& aGL, RikkaSurface* aSurface);
  ~RenderCompositorRikka() override;

  bool BeginFrame() override;
  wr::RenderedFrameId EndFrame(
      const nsTArray<wr::DeviceIntRect>& aDirtyRects) override;
  void Pause() override {}
  bool Resume() override { return true; }

  gl::GLContext* gl() const override { return mGL; }
  bool MakeCurrent() override;

  LayoutDeviceIntSize GetBufferSize() override;
  bool SurfaceOriginIsTopLeft() override { return true; }

  bool UseWindowPartialPresent() override;
  uint32_t GetMaxPartialPresentRects() override;
  size_t GetBufferAge() const override;

 private:
  struct Buffer {
    uint32_t mId = 0;
    gbm_bo* mBo = nullptr;
    void* mImage = nullptr;
    GLuint mTexture = 0;
    GLuint mFramebuffer = 0;
    uint64_t mFrame = 0;
  };

  bool ChooseFormat();
  bool Allocate(const gfx::IntSize& aSize);
  bool AllocateBuffer(Buffer& aBuffer, const gfx::IntSize& aSize);
  void ReleaseBuffers();
  void ReleaseBuffer(Buffer& aBuffer);
  Buffer* Acquire();
  int CreateFence();

  RefPtr<gl::GLContext> mGL;
  RefPtr<RikkaSurface> mSurface;
  Maybe<uint32_t> mFourcc;
  nsTArray<uint64_t> mModifiers;
  nsTArray<Buffer> mBuffers;
  gfx::IntSize mSize;
  GLuint mDepth = 0;
  Buffer* mCurrent = nullptr;
  uint64_t mFrameNumber = 0;
  size_t mBufferAge = 0;
};

}  // namespace mozilla::rikka

#endif  // mozilla_rikka_RenderCompositorRikka_h

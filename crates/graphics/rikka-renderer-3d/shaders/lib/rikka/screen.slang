import rikka.common;

static const uint RIKKA_SCREEN_PROJECTED = 1u;
static const uint RIKKA_SCREEN_FRAMED = 2u;

static const uint RIKKA_SCREEN_DISPLAY_ENCODED = 1u;

static const uint RIKKA_SCREEN_SOFT_TAPS = 8u;
static const float RIKKA_SCREEN_SOFT_REACH = 0.04;

struct RikkaScreen {
    float4x4 view_projection;
    uint image;
    uint sampler;
    uint mapping;
    uint encoding;
    float4 frame;
};

typealias RikkaScreenRef = RikkaScreen*;

bool rikka_screen_place(RikkaFrameRef frame, uint slot, float2 uv, float3 world_position,
                        out RikkaScreen screen, out float2 at) {
    at = uv;
    screen = (RikkaScreen)0;
    if (slot >= frame.screen_count) {
        return false;
    }
    screen = ((RikkaScreenRef)frame.screens)[slot];
    if (screen.image == RIKKA_NONE) {
        return false;
    }
    if (screen.mapping == RIKKA_SCREEN_PROJECTED) {
        float4 clip = mul(screen.view_projection, float4(world_position, 1.0));
        if (clip.w <= 1e-6) {
            return false;
        }
        at = clip.xy / clip.w * 0.5 + 0.5;
    } else if (screen.mapping == RIKKA_SCREEN_FRAMED) {
        at = uv * screen.frame.xy + screen.frame.zw;
    } else {
        return true;
    }
    return all(at >= float2(0.0)) && all(at <= float2(1.0));
}

float4 rikka_screen_texel(RikkaScreen screen, float2 at) {
    return rikka_images[NonUniformResourceIndex(screen.image)].SampleLevel(
        rikka_samplers[NonUniformResourceIndex(screen.sampler)], at, 0.0);
}

float4 rikka_screen_straight(RikkaScreen screen, float4 texel) {
    float alpha = saturate(texel.a);
    if (alpha <= 1e-4) {
        return float4(0.0);
    }
    float3 straight = max(texel.rgb / alpha, float3(0.0));
    if (screen.encoding == RIKKA_SCREEN_DISPLAY_ENCODED) {
        straight = rikka_decode_srgb(min(straight, float3(1.0)));
    }
    return float4(straight, alpha);
}

float4 rikka_screen(RikkaFrameRef frame, uint slot, float2 uv, float3 world_position) {
    RikkaScreen screen;
    float2 at;
    if (!rikka_screen_place(frame, slot, uv, world_position, screen, at)) {
        return float4(0.0);
    }
    return rikka_screen_straight(screen, rikka_screen_texel(screen, at));
}

float4 rikka_screen_soft(RikkaFrameRef frame, uint slot, float2 uv, float3 world_position,
                         float softness) {
    RikkaScreen screen;
    float2 at;
    if (!rikka_screen_place(frame, slot, uv, world_position, screen, at)) {
        return float4(0.0);
    }
    float4 texel = rikka_screen_texel(screen, at);
    float reach = saturate(softness) * RIKKA_SCREEN_SOFT_REACH;
    if (reach > 0.0) {
        float4 sum = texel;
        for (uint tap = 0u; tap < RIKKA_SCREEN_SOFT_TAPS; tap++) {
            float turn = (float(tap) + 0.5) / float(RIKKA_SCREEN_SOFT_TAPS) * 6.28318530718;
            float ring = (tap % 2u == 0u) ? 1.0 : 0.5;
            float2 offset = float2(cos(turn), sin(turn)) * reach * ring;
            sum += rikka_screen_texel(screen, saturate(at + offset));
        }
        texel = sum / float(RIKKA_SCREEN_SOFT_TAPS + 1u);
    }
    return rikka_screen_straight(screen, texel);
}

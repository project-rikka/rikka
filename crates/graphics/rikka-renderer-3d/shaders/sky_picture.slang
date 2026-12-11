import rikka.common;

static const uint RIKKA_PICTURE_DISPLAY_ENCODED = 1u;

struct Push {
    RikkaFrameRef frame;
    uint image;
    uint sampler;
    float2 scale;
    uint encoding;
    uint pad;
    float4 color;
};

[[vk::push_constant]] ConstantBuffer<Push> push;

[shader("fragment")]
float4 fragment_main([[vk::location(0)]] float2 uv) : SV_Target {
    float2 at = (uv - 0.5) * push.scale + 0.5;
    if (any(at < float2(0.0)) || any(at > float2(1.0))) {
        return float4(push.color.rgb, 1.0);
    }
    float4 texel = rikka_images[NonUniformResourceIndex(push.image)].SampleLevel(
        rikka_samplers[NonUniformResourceIndex(push.sampler)], at, 0.0);
    float alpha = saturate(texel.a);
    float3 shown = texel.rgb;
    if (push.encoding == RIKKA_PICTURE_DISPLAY_ENCODED) {
        shown = rikka_decode_srgb(saturate(shown));
    }
    return float4(lerp(push.color.rgb, shown, alpha), 1.0);
}

import rikka.effect;

struct Parameters {
    [Texture("colour")] uint picture;
    [Options("fill|fit|stretch")] [Default(0)] uint fit;
    [Default(1.0)] [Range(0.0, 1.0)] float opacity;
};

struct Push {
    Parameters* parameters;
    uint source;
    uint target;
    uint2 size;
};

[[vk::push_constant]] ConstantBuffer<Push> push;

static const uint FILL = 0u;
static const uint FIT = 1u;

float2 picture_scale(uint fit, float2 picture, float2 frame) {
    if (fit > FIT || any(picture <= float2(0.0))) {
        return float2(1.0);
    }
    float ratio = (picture.x / picture.y) / (frame.x / frame.y);
    bool wider = ratio > 1.0;
    if ((fit == FILL) == wider) {
        return float2(1.0 / ratio, 1.0);
    }
    return float2(1.0, ratio);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void cover(uint3 id: SV_DispatchThreadID) {
    int2 pixel = int2(id.xy);
    if (rikka_effect_outside(id.xy, push.size)) {
        return;
    }
    Parameters parameters = *push.parameters;
    float4 color = rikka_effect_load(push.source, pixel);
    float opacity = saturate(parameters.opacity);
    if (parameters.picture == RIKKA_NONE || opacity <= 0.0) {
        rikka_effect_store(push.target, pixel, color);
        return;
    }
    float2 picture = float2(rikka_effect_image_size(parameters.picture));
    float2 scale = picture_scale(parameters.fit, picture, float2(push.size));
    float2 at = (rikka_effect_uv(pixel, push.size) - 0.5) * scale + 0.5;
    if (any(at < float2(0.0)) || any(at > float2(1.0))) {
        rikka_effect_store(push.target, pixel, color);
        return;
    }
    float4 texel = rikka_effect_sample(parameters.picture, at);
    float alpha = saturate(texel.a) * opacity;
    float4 cover = float4(rikka_effect_encode(texel.rgb) * alpha, alpha);
    rikka_effect_store(push.target, pixel, cover + color * (1.0 - alpha));
}

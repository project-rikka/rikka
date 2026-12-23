import canvas.oklab;
import noise;
import srgb;

[[vk::binding(1, 0)]] [format("unknown")] WTexture2D<float4> images[];

struct Push {
    uint2 extent;
    uint target;
    float grain;
    float4 ground;
    float4 glows[3];
    float4 cloth;
    float4 sheen;
    float4 shade;
}

[[vk::push_constant]] ConstantBuffer<Push> pc;

struct Glow {
    float2 centre;
    float reach;
}

static const Glow GLOWS[3] = {
    { float2(-0.68, -0.34), 0.62 },
    { float2(0.62, -0.10), 0.56 },
    { float2(0.08, 0.50), 0.70 },
};

static const float WARP_SCALE = 1.1;
static const float WARP_REACH = 0.24;

static const float2 FOLD_ALONG = float2(0.940, -0.342);
static const float2 FOLD_ACROSS = float2(0.342, 0.940);
static const float FOLD_SPACING = 0.36;
static const float CREASE_SOFTNESS = 0.03;
static const float FOLD_GATHER = 0.35;
static const float FOLD_HEIGHT = 0.019;
static const float FOLD_FADING = 0.25;
static const float SWAY_HEIGHT = 0.024;
static const float SWAY_FREQUENCY = 3.0;
static const float SLOPE_STEP = 0.0015;
static const float3 LIGHT = float3(-0.36, -0.58, 0.73);
static const float CLOTH_TINT = 0.22;
static const float SHEEN_BROAD = 2.0;
static const float SHEEN_SHARP = 60.0;
static const float SHEEN_SHARP_SHARE = 0.7;

float3 aurora(float2 p, float half_width) {
    float2 warp = float2(
        fbm(p * WARP_SCALE + float2(3.1, 7.7)),
        fbm(p * WARP_SCALE + float2(-5.3, 1.9)));
    float2 q = p + warp * WARP_REACH;
    float3 lab = oklab_from_linear(pc.ground.rgb);
    for (uint index = 0; index < 3; index++) {
        Glow glow = GLOWS[index];
        float2 centre = float2(glow.centre.x * half_width, glow.centre.y);
        float2 away = (q - centre) / glow.reach;
        float weight = exp(-1.6 * dot(away, away)) * pc.glows[index].a;
        lab = lerp(lab, oklab_from_linear(pc.glows[index].rgb), weight);
    }
    return lab;
}

float drape(float2 p) {
    float along = dot(p, FOLD_ALONG);
    float across = dot(p, FOLD_ACROSS);
    float bend = 0.10 * sin(1.7 * along + 0.6) + 0.05 * sin(3.1 * along + 2.0)
        + 0.06 * gradient_noise(float2(0.9 * along, 0.6 * across) + float2(11.3, -2.4));
    float spacing = FOLD_SPACING * (1.0 + FOLD_GATHER * sin(1.1 * along + 1.4));
    float phase = (across + bend) / spacing * TAU;
    float lasting = smoothstep(-0.3, 0.4, gradient_noise(float2(0.8 * along, 1.2 * across) + float2(-7.1, 9.6)));
    float strength = FOLD_FADING + (1.0 - FOLD_FADING) * lasting;
    float half_turn = sin(0.5 * phase);
    float fold = 2.0 * sqrt(half_turn * half_turn + CREASE_SOFTNESS) - 1.0;
    float sway = sin(SWAY_FREQUENCY * across + 1.3 * along + 0.8);
    return FOLD_HEIGHT * strength * fold + SWAY_HEIGHT * sway;
}

float3 silk(float3 lab, float2 p) {
    float here = drape(p);
    float2 slope = float2(
        drape(p + float2(SLOPE_STEP, 0.0)) - here,
        drape(p + float2(0.0, SLOPE_STEP)) - here) / SLOPE_STEP;
    float3 normal = normalize(float3(-slope, 1.0));
    float3 light = normalize(LIGHT);
    float3 halfway = normalize(light + float3(0.0, 0.0, 1.0));

    float lit = dot(normal, light) - light.z;
    float facing = saturate((dot(normal, halfway) - halfway.z) / (1.0 - halfway.z));
    float gloss = pow(facing, SHEEN_BROAD) * (1.0 - SHEEN_SHARP_SHARE)
        + pow(saturate(dot(normal, halfway)), SHEEN_SHARP) * SHEEN_SHARP_SHARE;
    float flat_gloss = pow(halfway.z, SHEEN_SHARP) * SHEEN_SHARP_SHARE;
    gloss = max(gloss - flat_gloss, 0.0);

    lab = lerp(lab, oklab_from_linear(pc.cloth.rgb), CLOTH_TINT);
    lab.x += lit * pc.cloth.a;
    lab = lerp(lab, oklab_from_linear(pc.shade.rgb), saturate(-lit * 2.0) * pc.shade.a);
    lab = lerp(lab, oklab_from_linear(pc.sheen.rgb), saturate(gloss) * pc.sheen.a);
    return lab;
}

[shader("compute")]
[numthreads(16, 16, 1)]
void paint(uint3 id: SV_DispatchThreadID) {
    uint2 pixel = id.xy;
    if (pixel.x >= pc.extent.x || pixel.y >= pc.extent.y) {
        return;
    }
    float2 size = float2(pc.extent);
    float2 p = (float2(pixel) + 0.5 - 0.5 * size) / size.y;
    float half_width = 0.5 * size.x / size.y;

    float3 lab = silk(aurora(p, half_width), p);

    float2 corner = p / float2(half_width, 0.5);
    lab.x *= 1.0 - pc.ground.a * smoothstep(0.45, 1.45, length(corner));

    float3 grain = uniform3(uint3(pixel, 0x1b873593u));
    lab.x += pc.grain * (grain.x - 0.5);

    float3 encoded = srgb_encode(linear_from_oklab(lab));
    float3 dither = uniform3(uint3(pixel, 0x68e31da4u)) + uniform3(uint3(pixel, 0xb5297a4du)) - 1.0;
    encoded = saturate(encoded + dither * (1.0 / 255.0));
    images[NonUniformResourceIndex(pc.target)].Store(pixel, float4(encoded, 1.0));
}

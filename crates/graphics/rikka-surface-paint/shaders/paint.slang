[[vk::binding(0, 0)]] Texture2D<float4> pictures[];

static const uint MOST_NODES = 64u;

static const uint COLOR = 0u;
static const uint IMAGE = 1u;
static const uint PROJECTION = 2u;
static const uint SHAPE = 3u;
static const uint STROKE = 4u;
static const uint GRADIENT = 5u;
static const uint NOISE = 6u;
static const uint PATTERN = 7u;
static const uint REGION = 8u;
static const uint SURFACE = 9u;
static const uint RAMP = 10u;
static const uint ADJUST = 11u;
static const uint BLEND = 12u;

static const uint NOTHING = 0xffffffffu;
static const float FADE = 0.1;

struct Texel {
    float3 position;
    float openness;
    float3 normal;
    float curvature;
    float2 uv;
    uint regions;
    uint seen;
}

struct Node {
    uint kind;
    uint first_input;
    uint second_input;
    uint third_input;
    uint first;
    uint count;
    uint flags;
    uint picture;
    float4 a;
    float4 b;
    float4 c;
    float4 d;
    float4 e;
    float4 f;
}

struct Push {
    Texel* texels;
    Node* nodes;
    float4* data;
    uint* outputs;
    uint* pixels;
    uint texel_count;
    uint node_count;
    uint output_count;
    uint stride;
}

[[vk::push_constant]] ConstantBuffer<Push> pc;

float3 turned_back(float4 turn, float3 v) {
    float3 axis = -turn.xyz;
    float3 t = 2.0 * cross(axis, v);
    return v + turn.w * t + cross(axis, t);
}

float3 turned(float4 turn, float3 v) {
    float3 t = 2.0 * cross(turn.xyz, v);
    return v + turn.w * t + cross(turn.xyz, t);
}

float4 picture_texel(uint picture, int2 at, int2 size) {
    return pictures[NonUniformResourceIndex(picture)].Load(int3(clamp(at, int2(0), size - 1), 0));
}

float4 picture_at(uint picture, float2 uv, int2 size) {
    float2 at = float2(uv.x, 1.0 - uv.y) * float2(size) - 0.5;
    int2 low = int2(floor(at));
    float2 t = at - float2(low);
    float4 a = picture_texel(picture, low, size);
    float4 b = picture_texel(picture, low + int2(1, 0), size);
    float4 c = picture_texel(picture, low + int2(0, 1), size);
    float4 d = picture_texel(picture, low + int2(1, 1), size);
    a.rgb *= a.a;
    b.rgb *= b.a;
    c.rgb *= c.a;
    d.rgb *= d.a;
    float4 mixed = lerp(lerp(a, b, t.x), lerp(c, d, t.x), t.y);
    return mixed.a > 0.0 ? float4(mixed.rgb / mixed.a, mixed.a) : float4(0.0);
}

struct Seen {
    float2 at;
    float shown;
}

Seen from_view(Node node, Texel texel) {
    float3 local = turned_back(node.b, texel.position - node.a.xyz);
    float distance = node.c.y;
    float3 forward = turned(node.b, float3(0.0, 0.0, 1.0));
    Seen seen;
    seen.at = local.xy;
    float3 towards = forward;
    float in_front = 1.0;
    if (distance > 0.0) {
        float depth = distance - local.z;
        in_front = depth > 1e-4 ? 1.0 : 0.0;
        seen.at = local.xy * distance / max(depth, 1e-4);
        towards = normalize(node.a.xyz + forward * distance - texel.position);
    }
    float facing = dot(texel.normal, towards);
    seen.shown = in_front * smoothstep(node.c.z, node.c.z + FADE, facing);
    return seen;
}

float4 stops_at(Node node, float at) {
    float4 color = pc.data[node.first + 1u];
    for (uint index = 1u; index < node.count; index++) {
        float before = pc.data[node.first + (index - 1u) * 2u].x;
        float here = pc.data[node.first + index * 2u].x;
        float share = here > before ? saturate((at - before) / (here - before)) : (at >= here ? 1.0 : 0.0);
        color = lerp(color, pc.data[node.first + index * 2u + 1u], share);
    }
    return color;
}

float covered(float distance, float softness) {
    float soft = max(softness, 1e-6);
    float share = saturate(0.5 - distance / soft);
    return share * share * (3.0 - 2.0 * share);
}

float outline_distance(Node node, float2 at) {
    float low = 1e30;
    bool inside = false;
    uint count = node.count;
    bool closed = (node.flags & 2u) != 0u;
    for (uint index = 0u; index < count; index++) {
        float2 a = pc.data[node.first + index].xy;
        float2 b = pc.data[node.first + (index + 1u) % count].xy;
        if (index + 1u < count || closed) {
            float2 along = b - a;
            float2 from = at - a;
            float share = saturate(dot(from, along) / max(dot(along, along), 1e-20));
            low = min(low, length(from - along * share));
        }
        bool crosses = (a.y > at.y) != (b.y > at.y);
        if (crosses && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x) {
            inside = !inside;
        }
    }
    return closed && inside ? -low : low;
}

float ellipse_distance(Node node, float2 at) {
    float2 local = at - node.d.xy;
    float cosine = node.f.x;
    float sine = node.f.y;
    local = float2(cosine * local.x + sine * local.y, cosine * local.y - sine * local.x);
    float2 radii = max(node.d.zw, float2(1e-6));
    float outer = length(local / radii);
    float slope = length(local / (radii * radii));
    return slope > 1e-9 ? outer * (outer - 1.0) / slope : -min(radii.x, radii.y);
}

float4 shape(Node node, Texel texel) {
    Seen seen = from_view(node, texel);
    if (seen.shown <= 0.0) {
        return float4(0.0);
    }
    float distance = (node.flags & 1u) != 0u ? ellipse_distance(node, seen.at) : outline_distance(node, seen.at);
    float line = node.f.z;
    if (line > 0.0) {
        distance = abs(distance) - line * 0.5;
    }
    return float4(node.e.rgb, node.e.a * covered(distance, node.c.w) * seen.shown);
}

float4 stroke(Node node, Texel texel) {
    float low = 1e30;
    bool closed = (node.flags & 1u) != 0u;
    uint spans = closed ? node.count : max(node.count, 2u) - 1u;
    for (uint index = 0u; index < spans; index++) {
        float4 a = pc.data[node.first + min(index, node.count - 1u)];
        float4 b = pc.data[node.first + (closed ? (index + 1u) % node.count : min(index + 1u, node.count - 1u))];
        float3 along = b.xyz - a.xyz;
        float3 from = texel.position - a.xyz;
        float share = saturate(dot(from, along) / max(dot(along, along), 1e-20));
        low = min(low, length(from - along * share) - lerp(a.w, b.w, share) * 0.5);
    }
    return float4(node.a.rgb, node.a.a * covered(low, node.b.x));
}

float lattice(int3 at, uint seed) {
    uint3 v = uint3(at) * uint3(1664525u, 1013904223u, 2654435761u) + seed * 374761393u;
    uint h = v.x ^ (v.y << 7u) ^ (v.y >> 25u) ^ (v.z << 13u) ^ (v.z >> 19u);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return float(h) / 4294967295.0;
}

float smooth_noise(float3 at, uint seed) {
    int3 low = int3(floor(at));
    float3 t = at - float3(low);
    t = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    float value = 0.0;
    for (uint corner = 0u; corner < 8u; corner++) {
        int3 step = int3(int(corner & 1u), int((corner >> 1u) & 1u), int(corner >> 2u));
        float3 weight = lerp(1.0 - t, t, float3(step));
        value += lattice(low + step, seed) * weight.x * weight.y * weight.z;
    }
    return value;
}

float noise(Node node, Texel texel) {
    float3 at = texel.position / node.a.xyz;
    float sum = 0.0;
    float total = 0.0;
    float strength = 1.0;
    for (uint octave = 0u; octave < node.flags; octave++) {
        sum += smooth_noise(at, node.picture + octave) * strength;
        total += strength;
        strength *= 0.5;
        at = at * 2.0 + 17.3;
    }
    return total > 0.0 ? sum / total : 0.5;
}

float band(float at, float share, float soft) {
    float away = abs(at - floor(at) - 0.5);
    return covered(away - share * 0.5, soft);
}

float4 pattern(Node node, Texel texel) {
    float2 at = (node.flags & 4u) != 0u ? texel.uv : turned_back(node.b, texel.position - node.a.xyz).xy;
    float2 cell = at / node.c.xy;
    float share = node.c.z;
    float2 soft = node.c.w / node.c.xy;
    uint form = node.flags & 3u;
    float second = 0.0;
    if (form == 0u) {
        second = band(cell.x, share, soft.x);
    } else if (form == 1u) {
        float across = band(cell.x, share, soft.x);
        float down = band(cell.y, share, soft.y);
        second = across + down - 2.0 * across * down;
    } else {
        float2 from = (cell - floor(cell) - 0.5) * node.c.xy;
        second = covered(length(from) - share * 0.5 * min(node.c.x, node.c.y), node.c.w);
    }
    return lerp(node.d, node.e, second);
}

float brightness(float3 color) {
    return dot(color, float3(0.299, 0.587, 0.114));
}

float4 adjusted(Node node, float4 color) {
    float angle = radians(node.a.x);
    float3 axis = float3(0.57735027);
    float3 rgb = color.rgb * cos(angle) + cross(axis, color.rgb) * sin(angle)
        + axis * dot(axis, color.rgb) * (1.0 - cos(angle));
    rgb = lerp(float3(brightness(rgb)), rgb, node.a.y) * node.a.z;
    rgb = (rgb - 0.5) * node.a.w + 0.5;
    if ((node.flags & 1u) != 0u) {
        rgb = 1.0 - rgb;
    }
    return float4(saturate(rgb), color.a);
}

float3 mixed(uint mode, float3 base, float3 top) {
    switch (mode) {
        case 1u: return base * top;
        case 2u: return 1.0 - (1.0 - base) * (1.0 - top);
        case 3u: return lerp(2.0 * base * top, 1.0 - 2.0 * (1.0 - base) * (1.0 - top), step(0.5, base));
        case 4u: return saturate(base + top);
        case 5u: return saturate(base - top);
        case 6u: return min(base, top);
        case 7u: return max(base, top);
        case 8u: return lerp(2.0 * base * top + base * base * (1.0 - 2.0 * top), sqrt(base) * (2.0 * top - 1.0) + 2.0 * base * (1.0 - top), step(0.5, top));
        default: return top;
    }
}

float4 blended(Node node, float4 base, float4 top, float mask) {
    float amount = top.a * node.a.x * mask;
    float alpha = amount + base.a * (1.0 - amount);
    if (alpha <= 0.0) {
        return float4(0.0);
    }
    float3 over = lerp(top.rgb, mixed(node.flags, base.rgb, top.rgb), base.a);
    return float4((over * amount + base.rgb * base.a * (1.0 - amount)) / alpha, alpha);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void paint(uint3 id : SV_DispatchThreadID) {
    uint index = id.x + id.y * pc.stride;
    if (index >= pc.texel_count) {
        return;
    }
    Texel texel = pc.texels[index];
    float4 values[MOST_NODES] = {};
    for (uint at = 0u; at < pc.node_count; at++) {
        Node node = pc.nodes[at];
        float4 value = float4(0.0);
        switch (node.kind) {
            case COLOR:
                value = node.a;
                break;
            case IMAGE:
                value = picture_at(node.picture, texel.uv - floor(texel.uv), int2(node.d.xy));
                break;
            case PROJECTION: {
                Seen seen = from_view(node, texel);
                float2 uv = seen.at / float2(node.a.w, node.c.x) + 0.5;
                bool inside = all(uv >= 0.0) && all(uv <= 1.0);
                bool visible = node.flags == 0u || (texel.seen & node.flags) != 0u;
                if (inside && visible && seen.shown > 0.0) {
                    value = picture_at(node.picture, uv, int2(node.d.xy));
                    value.a *= seen.shown;
                }
                break;
            }
            case SHAPE:
                value = shape(node, texel);
                break;
            case STROKE:
                value = stroke(node, texel);
                break;
            case GRADIENT: {
                float3 along = node.b.xyz - node.a.xyz;
                float3 from = texel.position - node.a.xyz;
                float reach = max(dot(along, along), 1e-20);
                float share = node.flags != 0u ? length(from) / sqrt(reach) : dot(from, along) / reach;
                value = stops_at(node, share);
                break;
            }
            case NOISE:
                value = stops_at(node, noise(node, texel));
                break;
            case PATTERN:
                value = pattern(node, texel);
                break;
            case REGION:
                value = (texel.regions & node.flags) != 0u ? float4(1.0) : float4(0.0);
                break;
            case SURFACE: {
                float measure = texel.openness;
                if (node.flags == 1u) {
                    measure = texel.curvature;
                } else if (node.flags == 2u) {
                    measure = dot(texel.normal, node.a.xyz) * 0.5 + 0.5;
                }
                value = stops_at(node, measure);
                break;
            }
            case RAMP: {
                float4 input = values[node.first_input];
                value = stops_at(node, brightness(input.rgb) * input.a);
                break;
            }
            case ADJUST:
                value = adjusted(node, values[node.first_input]);
                break;
            case BLEND: {
                float mask = 1.0;
                if (node.third_input != NOTHING) {
                    float4 cover = values[node.third_input];
                    mask = brightness(cover.rgb) * cover.a;
                }
                value = blended(node, values[node.first_input], values[node.second_input], mask);
                break;
            }
            default:
                break;
        }
        values[at] = value;
    }
    for (uint output = 0u; output < pc.output_count; output++) {
        uint4 bytes = uint4(saturate(values[pc.outputs[output]]) * 255.0 + 0.5);
        pc.pixels[output * pc.texel_count + index] = bytes.r | (bytes.g << 8u) | (bytes.b << 16u) | (bytes.a << 24u);
    }
}

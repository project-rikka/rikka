import cloth.common;
__exported import physics.triangle;

static const uint ABOVE = 0x80000000u;
static const uint REMEMBERED = 0x40000000u;
static const uint CLOTH = 0x20000000u;
static const uint FIGURE_SHIFT = 24u;
static const uint FIGURE_MASK = 0x1fu;
static const uint INDEX_MASK = 0x00ffffffu;
static const uint OBSTACLE_MASK = 0x3fffffffu;
static const uint BODY_CANDIDATES = 8u;
static const uint CLOTH_CANDIDATES = 4u;
static const uint SOLID_CANDIDATES = 4u;
static const uint SOLID_PLANES = 4u;
static const uint CONTACT_WORDS = 25u;
static const uint CLOTH_WORD = 8u;
static const uint SOLID_WORD = 12u;
static const uint FLAG_WORD = 24u;
static const uint BODY_NEAREST = 4u;
static const uint COLLIDER_NEAREST = BODY_NEAREST;
static const uint NEAREST_WORDS = COLLIDER_NEAREST + 1u;
static const uint GEOMETRY_VECS = 5u;
static const uint TANGLED = 1u;
static const uint AIM_VECS = 7u;
static const uint AIM_CARRY = 5u;
static const uint PIECE_VECS = 11u;
static const uint PIECE_FELT = 1u;
static const uint PIECE_TURN = 2u;
static const uint PIECE_CARRIED = 3u;
static const uint PIECE_RESPONSE = 5u;
static const uint PIECE_CONTACT = 7u;
static const uint PIECE_SUPPORT = 8u;
static const uint PIECE_LAYER = 9u;
static const uint PIECE_GRAB = 10u;
static const uint UNDER = 1u;
static const uint FOLLOWER = 2u;
static const uint SEAM = 4u;
static const float ADRIFT = -1.0;
static const uint NO_COLLIDER = 0xffffu;
static const uint SHAPE_KIND = 0xffu;
static const uint SHAPE_LIMB = 8u;
static const uint OUTSIDE_SOLID = 0x10000u;
static const uint CLOSED_FACE = 1u;
static const uint OUTSIDE_FACE = 2u;
static const uint GRID_CELLS = 196608u;
static const uint LEVELS = 3u;
static const uint LEVEL_CELLS = 65536u;
static const float FINE_CELL = 0.025;
static const float MIDDLE_CELL = 0.05;
static const float COARSE_CELL = 0.12;
static const uint LARGE_OBSTACLES = 4096u;
static const float BAND = 0.01;
static const float FOREVER = 1.0e30;
static const float SNUG_LAYERS = 2.0;
static const float MAX_SWEEP_STEP = 0.04;
static const float RELIEF_STEP = 5.0e-5;
static const uint RELIEF_LEVELS = 4096u;

[ForceInline]
bool sewn_on(float inverse_mass, float flags, float fastening, float4 velocity) {
    return inverse_mass == 0.0 || ((uint(flags) & SEAM) != 0u && fastening >= 1.0 && velocity.w >= 0.0);
}

[ForceInline]
bool is_sewn(ReadVec4s traits, ReadVec4s pieces, uint particle, float4 velocity) {
    uint at = TRAIT_VECS * particle;
    float flags = traits[at + 5u].w;
    float fastening = 0.0;
    if ((uint(flags) & SEAM) != 0u) {
        fastening = pieces[PIECE_VECS * asuint(traits[at + 3u].x) + PIECE_GRAB].y;
    }
    return sewn_on(traits[at].x, flags, fastening, velocity);
}

[ForceInline]
float relief_above(float4 rest) {
    return float(uint(rest.w) / RELIEF_LEVELS) * RELIEF_STEP;
}

[ForceInline]
float relief_below(float4 rest) {
    return float(uint(rest.w) % RELIEF_LEVELS) * RELIEF_STEP;
}

[ForceInline]
float relief_on(float4 rest, bool above) {
    return above ? relief_above(rest) : relief_below(rest);
}

float2 corner_relief(ReadVec4s rest, uint4 corners) {
    float4 ra = rest[corners.x];
    float4 rb = rest[corners.y];
    float4 rc = rest[corners.z];
    return float2(
        max(max(relief_above(ra), relief_above(rb)), relief_above(rc)),
        max(max(relief_below(ra), relief_below(rb)), relief_below(rc)));
}

[ForceInline]
float remembered_side(uint entry, float plane) {
    if ((entry & REMEMBERED) != 0u) {
        return (entry & ABOVE) != 0u ? 1.0 : -1.0;
    }
    return plane >= 0.0 ? 1.0 : -1.0;
}

struct Figure : INonWritable {
    ReadVec4s positions;
    ReadVec4s step_start;
    ReadVec4s rest;
    ReadVec4s traits;
    ReadUvec4s triangles;
    ReadVec4s pieces;
    ReadVec4s body_from;
    ReadVec4s body_to;
    ReadUvec4s body_triangles;
    ReadUints incident_starts;
    ReadUints incident;
    ReadVec4s step_motion;
    ReadVec4s substep_start;
    ReadVec4s substep_motion;
    uint4 counts;

    static Figure load_from<let ALIGN : int>(Figure* address) {
        return {
            load_non_writable<8>(__getAddress(address->positions)),
            load_non_writable<8>(__getAddress(address->step_start)),
            load_non_writable<8>(__getAddress(address->rest)),
            load_non_writable<8>(__getAddress(address->traits)),
            load_non_writable<8>(__getAddress(address->triangles)),
            load_non_writable<8>(__getAddress(address->pieces)),
            load_non_writable<8>(__getAddress(address->body_from)),
            load_non_writable<8>(__getAddress(address->body_to)),
            load_non_writable<8>(__getAddress(address->body_triangles)),
            load_non_writable<8>(__getAddress(address->incident_starts)),
            load_non_writable<8>(__getAddress(address->incident)),
            load_non_writable<8>(__getAddress(address->step_motion)),
            load_non_writable<8>(__getAddress(address->substep_start)),
            load_non_writable<8>(__getAddress(address->substep_motion)),
            load_non_writable<16>(__getAddress(address->counts)),
        };
    }
};

typealias Figures = NonWritableBuffer<Figure, 16>;

[ForceInline]
uint obstacle_figure(uint id) {
    return (id >> FIGURE_SHIFT) & FIGURE_MASK;
}

[ForceInline]
uint obstacle_index(uint id) {
    return id & INDEX_MASK;
}

bool obstacle_is_cloth(uint id) {
    return (id & CLOTH) != 0u;
}

uint grid_hash(int3 cell, uint level) {
    uint h = uint(cell.x) * 73856093u ^ uint(cell.y) * 19349663u ^ uint(cell.z) * 83492791u;
    return (h & (LEVEL_CELLS - 1u)) + level * LEVEL_CELLS;
}

float level_cell(uint level) {
    return level == 0u ? FINE_CELL : (level == 1u ? MIDDLE_CELL : COARSE_CELL);
}

int3 grid_cell(float3 x, uint level) {
    return int3(floor(x / level_cell(level)));
}

[ForceInline]
float3 face_normal(float3 a, float3 b, float3 c) {
    float3 n = cross(b - a, c - a);
    float length_squared = dot(n, n);
    return length_squared > 1.0e-24 ? n * rsqrt(length_squared) : float3(0.0);
}

struct Snug {
    bool in_range;
    bool above;
    bool valid;
    float apart;
    float rest_distance;
};

Snug snug_layer(ReadVec4s rest, uint4 corners, float3 at, float thick) {
    float4 ra = rest[corners.x];
    float4 rb = rest[corners.y];
    float4 rc = rest[corners.z];
    Closest closest = closest_on_triangle(at, ra.xyz, rb.xyz, rc.xyz);
    float apart = distance(at, closest.point);
    float3 normal = face_normal(ra.xyz, rb.xyz, rc.xyz);
    bool valid = any(normal != float3(0.0));
    bool above = dot(at - ra.xyz, normal) >= 0.0;
    float cover = above ? dot(closest.weights, float3(relief_above(ra), relief_above(rb), relief_above(rc))) : 0.0;
    float clearance = apart - cover;
    return Snug(clearance < SNUG_LAYERS * thick, above, valid, clearance, apart);
}

bool segment_crosses(float3 p, float3 q, float3 a, float3 b, float3 c) {
    float3 n = cross(b - a, c - a);
    float dp = dot(p - a, n);
    float dq = dot(q - a, n);
    if (dp * dq >= 0.0) {
        return false;
    }
    float t = dp / (dp - dq);
    float3 hit = p + (q - p) * t;
    float3 e0 = cross(b - a, hit - a);
    float3 e1 = cross(c - b, hit - b);
    float3 e2 = cross(a - c, hit - c);
    return dot(e0, n) > 0.0 && dot(e1, n) > 0.0 && dot(e2, n) > 0.0;
}

struct Collider : INonWritable {
    float4 start;
    float4 end;
    uint4 shape;

    static Collider load_from<let ALIGN : int>(Collider* address) {
        return {
            load_non_writable<16>(__getAddress(address->start)),
            load_non_writable<16>(__getAddress(address->end)),
            load_non_writable<16>(__getAddress(address->shape)),
        };
    }
};

typealias Colliders = NonWritableBuffer<Collider, 16>;

[ForceInline]
bool is_capsule(uint4 shape) {
    return (shape.x & SHAPE_KIND) == 0u;
}

[ForceInline]
bool limb_outside(uint limbs, uint limb) {
    return limb != 0u && ((limbs >> (limb - 1u)) & 1u) != 0u;
}

[ForceInline]
float tapered_along(float3 a, float3 b, float2 radii, float3 x) {
    float3 axis = b - a;
    float length_squared = dot(axis, axis);
    float span = sqrt(length_squared);
    float difference = radii.x - radii.y;
    float along = radii.x >= radii.y ? 0.0 : 1.0;
    if (span > abs(difference)) {
        float3 offset = x - a;
        float straight = dot(offset, axis) / length_squared;
        float away = length(offset - axis * straight);
        float sine = difference / span;
        float lean = sine * rsqrt(1.0 - sine * sine) / span;
        along = clamp(straight - away * lean, 0.0, 1.0);
    }
    return along;
}

float2 collider_distance(Collider collider, ReadVec4s planes, float3 x, out float3 outward) {
    if (is_capsule(collider.shape)) {
        float3 a = collider.start.xyz;
        float3 ab = collider.end.xyz - a;
        float t = tapered_along(a, collider.end.xyz, float2(collider.start.w, collider.end.w), x);
        float radius = lerp(collider.start.w, collider.end.w, t);
        float3 away = x - (a + ab * t);
        float distance = length(away);
        outward = distance > 1.0e-9 ? away / distance : float3(0.0, 1.0, 0.0);
        return float2(distance - radius, radius);
    }
    float deepest = -FOREVER;
    outward = float3(0.0, 1.0, 0.0);
    for (uint k = 0u; k < collider.shape.z; ++k) {
        float4 plane = planes[collider.shape.y + k];
        float d = dot(plane.xyz, x) - plane.w;
        if (d > deepest) {
            deepest = d;
            outward = plane.xyz;
        }
    }
    return float2(deepest, asfloat(collider.shape.w));
}

float2 collider_distance_past(Collider collider, ReadVec4s planes, float3 x, float enough) {
    if (is_capsule(collider.shape)) {
        float3 outward;
        return collider_distance(collider, planes, x, outward);
    }
    float deepest = -FOREVER;
    for (uint k = 0u; k < collider.shape.z && deepest <= enough; ++k) {
        float4 plane = planes[collider.shape.y + k];
        deepest = max(deepest, dot(plane.xyz, x) - plane.w);
    }
    return float2(deepest, asfloat(collider.shape.w));
}



__exported import cloth.common;
__exported import cloth.world;
__exported import cloth.grid;

static const float PUSH_UNIT = 1.0e-9;
static const float WEIGHT_UNIT = 1.0e-6;
static const float LEAST_WEIGHT = 1.0e-4;
static const uint PUSH_WORDS = 4u;
static const uint EDGE_PAIR = 0x80000000u;
static const uint BODY_PAIR = 0x40000000u;
static const uint VERTEX_MASK = 0x3fffffffu;
static const uint PRESSING_PAIR = 0x80000000u;
static const uint TANGLE_WORDS = 6u;
static const uint JUDGED_PER_GROUP = 128u;
static const uint BODY_TANGLE = 0u;
static const uint CLOTH_TANGLE = 1u;
static const uint BODY_ASTRAY = 2u;
static const uint CLOTH_ASTRAY = 3u;
static const uint FRICTION = 4u;
static const uint IN_HAND = 5u;
static const uint TO_ASTRAY = 2u;
static const uint INSIDE = 2u;
static const uint NOT_A_SURFACE = 0xffffffffu;
static const float BODY_MASS = 0.0;
static const float SEWN_MASS = -1.0;
static const uint FACE_SIDES = 7u;
static const uint FACE_CLOSED = 8u;
static const uint FACE_FIGURE = 8u;
static const uint FIRST_ARM = 3u;
static const uint LAST_ARM = 4u;

struct Surface : INonWritable {
    ReadUvec4s triangles;
    ReadUvec4s body_triangles;
    ReadUvec2s edges;
    ReadUvec2s body_edges;
    ReadUints borders;
    ReadVec4s rest;
    ReadVec4s body_rest;
    ReadVec4s traits;
    ReadVec4s starts;
    ReadVec4s aims;
    Vec4s positions;
    Vec4s velocities;
    Vec4s held;
    ReadVec4s posed_from;
    ReadVec4s posed_to;
    ReadUints contacts;
    ReadVec4s geometry;
    ReadVec4s pieces;
    ReadVec4s step_start;
    Uints fastest;
    ReadVec4s normals;
    ReadUints padding;
    uint4 counts;
    uint4 bases;
    float4 grips;
    float4 pivot;
    float4 shift;
    float4 turn;

    static Surface load_from<let ALIGN : int>(Surface* address) {
        return {
            load_non_writable<8>(__getAddress(address->triangles)),
            load_non_writable<8>(__getAddress(address->body_triangles)),
            load_non_writable<8>(__getAddress(address->edges)),
            load_non_writable<8>(__getAddress(address->body_edges)),
            load_non_writable<8>(__getAddress(address->borders)),
            load_non_writable<8>(__getAddress(address->rest)),
            load_non_writable<8>(__getAddress(address->body_rest)),
            load_non_writable<8>(__getAddress(address->traits)),
            load_non_writable<8>(__getAddress(address->starts)),
            load_non_writable<8>(__getAddress(address->aims)),
            load_non_writable<8>(__getAddress(address->positions)),
            load_non_writable<8>(__getAddress(address->velocities)),
            load_non_writable<8>(__getAddress(address->held)),
            load_non_writable<8>(__getAddress(address->posed_from)),
            load_non_writable<8>(__getAddress(address->posed_to)),
            load_non_writable<8>(__getAddress(address->contacts)),
            load_non_writable<8>(__getAddress(address->geometry)),
            load_non_writable<8>(__getAddress(address->pieces)),
            load_non_writable<8>(__getAddress(address->step_start)),
            load_non_writable<8>(__getAddress(address->fastest)),
            load_non_writable<8>(__getAddress(address->normals)),
            load_non_writable<8>(__getAddress(address->padding)),
            load_non_writable<16>(__getAddress(address->counts)),
            load_non_writable<16>(__getAddress(address->bases)),
            load_non_writable<16>(__getAddress(address->grips)),
            load_non_writable<16>(__getAddress(address->pivot)),
            load_non_writable<16>(__getAddress(address->shift)),
            load_non_writable<16>(__getAddress(address->turn)),
        };
    }

    uint particles() {
        return counts.x;
    }

    uint vertices() {
        return counts.x + counts.z;
    }

    bool follows(uint particle) {
        return (uint(traits[TRAIT_VECS * particle + 5u].w) & FOLLOWER) != 0u;
    }

    uint piece_of(uint particle) {
        return asuint(traits[TRAIT_VECS * particle + 3u].x);
    }

    bool is_sheet(uint particle) {
        return pieces[PIECE_VECS * piece_of(particle) + PIECE_CONTACT].x > 0.5;
    }

    bool sewn(uint particle) {
        return is_sewn(traits, pieces, particle, velocities[particle]);
    }

    uint limb_of(uint vertex) {
        return uint(body_rest[vertex].w);
    }

    bool is_arm(uint limb) {
        return limb >= FIRST_ARM && limb <= LAST_ARM;
    }

    float touching(uint limb) {
        return is_arm(limb) ? (limb == FIRST_ARM ? grips.x : grips.y) : 0.0;
    }

    bool only_presses(uint limb, uint particle) {
        return limb_outside(asuint(pieces[PIECE_VECS * piece_of(particle) + PIECE_LAYER].z), limb);
    }

    uint guide_of(uint follower) {
        return uint(traits[TRAIT_VECS * follower + 4u].z);
    }

    float3 carried(float3 x) {
        float angle = turn.w;
        float3 away = x - pivot.xyz;
        return pivot.xyz + shift.xyz + (angle != 0.0 ? rotate_about(away, turn.xyz, angle) : away);
    }

    float3 body_goal(uint vertex) {
        return lerp(posed_from[vertex].xyz, posed_to[vertex].xyz, shift.w);
    }

    uint cloth_vertex(uint particle) {
        return bases.x + particle;
    }

    uint body_vertex(uint vertex) {
        return bases.x + counts.x + vertex;
    }

    uint obstacles() {
        return counts.y + counts.w;
    }

    uint3 corners(uint obstacle) {
        if (obstacle < counts.y) {
            return triangles[obstacle].xyz + bases.x;
        }
        return body_triangles[obstacle - counts.y].xyz + (bases.x + counts.x);
    }

    bool closed(uint obstacle) {
        return obstacle >= counts.y && (body_triangles[obstacle - counts.y].w & CLOSED_FACE) != 0u;
    }

    float3 rest_of(uint vertex) {
        uint local = vertex - bases.x;
        if (local < counts.x) {
            return rest[local].xyz;
        }
        return body_rest[local - counts.x].xyz;
    }
};

typealias Surfaces = NonWritableBuffer<Surface, 16>;

struct Swept {
    float3 low;
    float3 high;
    float travel;

    __init() {
        low = float3(FOREVER);
        high = float3(-FOREVER);
        travel = 0.0;
    }

    [mutating]
    void cover(float3 from, float4 goal) {
        float slack = goal.w;
        low = min(low, min(from, goal.xyz) - slack);
        high = max(high, max(from, goal.xyz) + slack);
        travel = max(travel, distance(from, goal.xyz) + slack);
    }

    bool meets(Swept other) {
        return all(low <= other.high) && all(other.low <= high);
    }
};

Swept swept_triangle(ReadVec4s now, ReadVec4s goal, uint3 corners) {
    Swept swept = Swept();
    swept.cover(now[corners.x].xyz, goal[corners.x]);
    swept.cover(now[corners.y].xyz, goal[corners.y]);
    swept.cover(now[corners.z].xyz, goal[corners.z]);
    return swept;
}

struct Approach {
    float3 normal;
    float apart;
    float4 weights;
};

float3 across(float3 away, float3 along) {
    float span = dot(along, along);
    return span > 1.0e-20 ? away - along * (dot(away, along) / span) : away;
}

float3 unit(float3 v) {
    float span = dot(v, v);
    return span > 1.0e-24 ? v * rsqrt(span) : float3(0.0);
}

Approach vertex_approach(float3 p, float3 a, float3 b, float3 c) {
    Closest closest = closest_on_triangle(p, a, b, c);
    float3 away = p - closest.point;
    float3 normal;
    if (closest.face) {
        float3 face = face_normal(a, b, c);
        normal = dot(away, face) >= 0.0 ? face : -face;
    } else if (closest.weights.x == 0.0 && closest.weights.y > 0.0 && closest.weights.z > 0.0) {
        normal = unit(across(away, c - b));
    } else if (closest.weights.y == 0.0 && closest.weights.x > 0.0 && closest.weights.z > 0.0) {
        normal = unit(across(away, c - a));
    } else if (closest.weights.z == 0.0 && closest.weights.x > 0.0 && closest.weights.y > 0.0) {
        normal = unit(across(away, b - a));
    } else {
        normal = unit(away);
    }
    return Approach(normal, length(away), float4(1.0, closest.weights));
}

Approach edge_approach(float3 a, float3 b, float3 c, float3 d) {
    float2 at = closest_between_segments(a, b, c, d);
    float3 away = lerp(a, b, at.x) - lerp(c, d, at.y);
    bool within_first = at.x > 0.0 && at.x < 1.0;
    bool within_second = at.y > 0.0 && at.y < 1.0;
    float3 first = b - a;
    float3 second = d - c;
    float3 square = cross(first, second);
    float3 normal;
    if (within_first && within_second && dot(square, square) > 1.0e-6 * dot(first, first) * dot(second, second)) {
        float3 level = unit(square);
        normal = dot(away, level) >= 0.0 ? level : -level;
    } else if (within_first) {
        normal = unit(across(away, first));
    } else if (within_second) {
        normal = unit(across(away, second));
    } else {
        normal = unit(away);
    }
    return Approach(normal, length(away), float4(1.0 - at.x, at.x, 1.0 - at.y, at.y));
}

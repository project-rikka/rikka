import cloth.guard;

static const uint CLOTH_VERTEX = 0u;
static const uint CLOTH_EDGE = 1u;
static const uint BODY_VERTEX = 2u;
static const uint BODY_EDGE = 3u;
static const float LAST_RESORT = 0.5;
static const float FROM_WITHIN = 0.5;
static const int FARTHEST_CELLS = 32;

struct Push {
    Surfaces surfaces;
    ReadVec4s now;
    ReadVec4s goal;
    Uints tangles;
    ReadUvec4s faces;
    ReadUints cells;
    ReadUints items;
    ReadVec4s spheres;
    ReadUints large;
    Uvec4s pairs;
    Floats gaps;
    Uints count;
    uint listed;
    uint capacity;
    uint kind;
    uint lanes;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

struct Query {
    uint kind;
    uint figure;
    Surface surface;
    uint2 ids;
    bool listed;
    Swept swept;

    bool is_edge() {
        return kind == CLOTH_EDGE || kind == BODY_EDGE;
    }

    bool is_cloth() {
        return kind == CLOTH_VERTEX || kind == CLOTH_EDGE;
    }

    bool touches(uint vertex) {
        return ids.x == vertex || ids.y == vertex;
    }
};

float3 at_now(uint vertex) {
    return pc.now[vertex].xyz;
}

bool is_free(uint vertex) {
    return pc.now[vertex].w > 0.0;
}

void emit(uint4 ids, uint kind, bool pressing, float gap) {
    uint slot = queue_atomic_add(pc.count.at(0), 1u);
    if (slot < pc.capacity) {
        pc.pairs[slot] = uint4(ids.x | kind, ids.y | (pressing ? PRESSING_PAIR : 0u), ids.zw);
        pc.gaps[slot] = gap;
    }
}

float wanted_gap(Surface surface, uint vertex, bool against_body) {
    uint local = vertex - surface.bases.x;
    if (local >= surface.particles()) {
        return FOREVER;
    }
    if (against_body) {
        return surface.traits[TRAIT_VECS * local + 4u].w;
    }
    return surface.traits[TRAIT_VECS * local + 1u].z;
}

float gap_between(Query q, uint other_figure, uint4 ids, bool edges, bool against_body) {
    Surface other = q.surface;
    if (q.figure != other_figure) {
        other = pc.surfaces[other_figure];
    }
    uint own_count = edges ? 2u : 1u;
    float gap = FOREVER;
    uint list[4] = { ids.x, ids.y, ids.z, ids.w };
    for (uint k = 0u; k < 4u; ++k) {
        if (k < own_count) {
            gap = min(gap, wanted_gap(q.surface, list[k], against_body));
        } else {
            gap = min(gap, wanted_gap(other, list[k], against_body));
        }
    }
    if (q.figure == other_figure) {
        float3 a = q.surface.rest_of(ids.x);
        float3 b = q.surface.rest_of(ids.y);
        float3 c = q.surface.rest_of(ids.z);
        float3 d = q.surface.rest_of(ids.w);
        float apart;
        if (edges) {
            float2 at = closest_between_segments(a, b, c, d);
            apart = distance(lerp(a, b, at.x), lerp(c, d, at.y));
        } else {
            apart = distance(a, closest_on_triangle(a, b, c, d).point);
        }
        gap = min(gap, apart);
    }
    return gap * LAST_RESORT;
}

bool only_presses(Query q, uint figure, uint cloth, uint body) {
    Surface surface = q.surface;
    return figure == q.figure
        && surface.only_presses(surface.limb_of(body - surface.body_vertex(0u)), cloth - surface.bases.x);
}

bool comes_from_within(Surface surface, uint3 cloth, float3 weights, float3 away) {
    uint first = surface.bases.x;
    float3 outward = surface.normals[cloth.x - first].xyz * weights.x
        + surface.normals[cloth.y - first].xyz * weights.y
        + surface.normals[cloth.z - first].xyz * weights.z;
    return dot(away, outward) >= FROM_WITHIN * length(away) * length(outward);
}

bool within_reach(Query q, float apart, float travel) {
    return apart <= q.swept.travel + travel;
}

void entangle(uint vertex, uint tangle, uint how = 1u) {
    queue_atomic_max(pc.tangles.at(TANGLE_WORDS * vertex + tangle), how);
}

void entangle_piercing(Query q, uint3 corners, bool against_body, bool closed) {
    uint tangle = against_body ? BODY_TANGLE : CLOTH_TANGLE;
    entangle(q.ids.x, tangle);
    entangle(q.ids.y, tangle);
    entangle(corners.x, tangle);
    entangle(corners.y, tangle);
    entangle(corners.z, tangle);
    uint how = closed ? INSIDE : 1u;
    float3 a = at_now(corners.x);
    float3 outward = face_normal(a, at_now(corners.y), at_now(corners.z));
    if (!closed || dot(outward, at_now(q.ids.x) - a) < 0.0) {
        entangle(q.ids.x, tangle + TO_ASTRAY, how);
    }
    if (!closed || dot(outward, at_now(q.ids.y) - a) < 0.0) {
        entangle(q.ids.y, tangle + TO_ASTRAY, how);
    }
}

void consider(Query q, uint obstacle, Swept swept, uint4 face) {
    uint3 corners = face.xyz;
    uint figure = face.w >> FACE_FIGURE;
    bool other_cloth = obstacle_is_cloth(obstacle);
    bool against_body = !(q.is_cloth() && other_cloth);
    float3 a = at_now(corners.x);
    float3 b = at_now(corners.y);
    float3 c = at_now(corners.z);
    bool own_free = is_free(q.ids.x) || is_free(q.ids.y);
    bool other_free = is_free(corners.x) || is_free(corners.y) || is_free(corners.z);
    if (!own_free && !other_free) {
        return;
    }
    if (!q.is_edge()) {
        if (q.touches(corners.x) || q.touches(corners.y) || q.touches(corners.z)) {
            return;
        }
        float3 p = at_now(q.ids.x);
        Closest closest = closest_on_triangle(p, a, b, c);
        if (within_reach(q, distance(p, closest.point), swept.travel)) {
            bool pressing = false;
            if (against_body) {
                uint3 cloth = q.is_cloth() ? uint3(q.ids.x) : corners;
                float3 weights = q.is_cloth() ? float3(1.0, 0.0, 0.0) : closest.weights;
                float3 away = q.is_cloth() ? p - closest.point : closest.point - p;
                pressing = only_presses(q, figure, cloth.x, q.is_cloth() ? corners.x : q.ids.x);
                if (pressing && comes_from_within(q.surface, cloth, weights, away)) {
                    return;
                }
            }
            uint4 ids = uint4(q.ids.x, corners);
            emit(ids, against_body ? BODY_PAIR : 0u, pressing, gap_between(q, figure, ids, false, against_body));
        }
        return;
    }
    float3 p0 = at_now(q.ids.x);
    float3 p1 = at_now(q.ids.y);
    bool shares = q.touches(corners.x) || q.touches(corners.y) || q.touches(corners.z);
    if (!shares && segment_crosses(p0, p1, a, b, c)) {
        entangle_piercing(q, corners, against_body, (face.w & FACE_CLOSED) != 0u);
    }
    if (!q.is_cloth()) {
        return;
    }
    uint owned = face.w & FACE_SIDES;
    uint loop[4] = { corners.x, corners.y, corners.z, corners.x };
    for (uint side = 0u; side < 3u; ++side) {
        uint2 ends = uint2(loop[side], loop[side + 1u]);
        if ((owned & (1u << side)) == 0u || q.touches(ends.x) || q.touches(ends.y)) {
            continue;
        }
        if (!own_free && !is_free(ends.x) && !is_free(ends.y)) {
            continue;
        }
        if (other_cloth && q.listed) {
            uint2 mine = uint2(min(q.ids.x, q.ids.y), max(q.ids.x, q.ids.y));
            uint2 others = uint2(min(ends.x, ends.y), max(ends.x, ends.y));
            if (mine.x > others.x || (mine.x == others.x && mine.y > others.y)) {
                continue;
            }
        }
        float3 e0 = at_now(ends.x);
        float3 e1 = at_now(ends.y);
        float2 at = closest_between_segments(p0, p1, e0, e1);
        float3 away = lerp(p0, p1, at.x) - lerp(e0, e1, at.y);
        if (within_reach(q, length(away), swept.travel)) {
            bool pressing = against_body && only_presses(q, figure, q.ids.x, ends.x);
            if (pressing && comes_from_within(q.surface, q.ids.xyy, float3(1.0 - at.x, at.x, 0.0), away)) {
                continue;
            }
            uint4 ids = uint4(q.ids, ends);
            uint pair = EDGE_PAIR | (against_body ? BODY_PAIR : 0u);
            emit(ids, pair, pressing, gap_between(q, figure, ids, true, against_body));
        }
    }
}

void walk(Query q, bool cloth, uint lane) {
    uint seen = 0u;
    float3 low = q.swept.low;
    float3 high = q.swept.high;
    float3 centre = 0.5 * (low + high);
    float radius = 0.5 * length(high - low);
    for (uint level = COARSER; level < LEVELS; ++level) {
        int3 from = grid_cell(low, level);
        int3 to = min(grid_cell(high, level), from + int3(FARTHEST_CELLS));
        for (int z = from.z; z <= to.z; ++z) {
            for (int y = from.y; y <= to.y; ++y) {
                for (int x = from.x; x <= to.x; ++x) {
                    int3 here = int3(x, y, z);
                    uint cell = parted_hash(here, level, cloth);
                    uint start = pc.cells[cell];
                    uint end = pc.cells[cell + 1u];
                    uint offset = (lane + pc.lanes - seen % pc.lanes) % pc.lanes;
                    seen += end - start;
                    for (uint at = start + offset; at < end; at += pc.lanes) {
                        float4 sphere = pc.spheres[at];
                        if (distance(centre, sphere.xyz) > radius + abs(sphere.w)) {
                            continue;
                        }
                        uint obstacle = pc.items[at];
                        uint4 face = pc.faces[obstacle & ~CLOTH];
                        Swept swept = swept_triangle(pc.now, pc.goal, face.xyz);
                        if (any(max(from, grid_cell(swept.low, level)) != here) || !q.swept.meets(swept)) {
                            continue;
                        }
                        consider(q, obstacle, swept, face);
                    }
                }
            }
        }
    }
}

void walk_large(Query q, uint lane) {
    uint large = min(pc.large[0], LARGE_OBSTACLES);
    for (uint k = lane; k < large; k += pc.lanes) {
        uint obstacle = pc.large[1u + k];
        if (!obstacle_is_cloth(obstacle) && !q.is_cloth()) {
            continue;
        }
        uint4 face = pc.faces[obstacle & ~CLOTH];
        Swept swept = swept_triangle(pc.now, pc.goal, face.xyz);
        if (q.swept.meets(swept)) {
            consider(q, obstacle, swept, face);
        }
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint at = thread.x / pc.lanes;
    uint lane = thread.x % pc.lanes;
    uint kind = pc.kind;
    for (uint figure = 0u; figure < pc.listed; ++figure) {
        Surface surface = pc.surfaces[figure];
        uint counts[4] = { surface.counts.x, surface.bases.y, surface.counts.z, surface.bases.z };
        if (at >= counts[kind]) {
            at -= counts[kind];
            continue;
        }
        uint2 ids;
        if (kind == CLOTH_VERTEX) {
            if (surface.follows(at)) {
                return;
            }
            ids = uint2(surface.cloth_vertex(at));
        } else if (kind == CLOTH_EDGE) {
            ids = surface.edges[at] + surface.bases.x;
        } else if (kind == BODY_VERTEX) {
            ids = uint2(surface.body_vertex(at));
        } else {
            ids = surface.body_edges[at] + (surface.bases.x + surface.counts.x);
        }
        Swept swept = Swept();
        swept.cover(pc.now[ids.x].xyz, pc.goal[ids.x]);
        swept.cover(pc.now[ids.y].xyz, pc.goal[ids.y]);
        bool listed = kind == CLOTH_EDGE && at < surface.bases.w;
        Query query = Query(kind, figure, surface, ids, listed, swept);
        walk(query, true, lane);
        if (query.is_cloth()) {
            walk(query, false, lane);
        }
        walk_large(query, lane);
        return;
    }
}

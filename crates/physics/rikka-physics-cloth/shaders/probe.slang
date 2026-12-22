import cloth.common;
import cloth.world;
import cloth.job;

static const uint LANES = 16u;
static const uint PARTICLES = 4u;
static const uint MERGED = BODY_CANDIDATES + CLOTH_CANDIDATES;

groupshared float merged_keys[PARTICLES][LANES][MERGED];
groupshared uint merged_ids[PARTICLES][LANES][MERGED];
groupshared float collider_keys[PARTICLES][LANES][SOLID_CANDIDATES];
groupshared uint collider_ids[PARTICLES][LANES][SOLID_CANDIDATES];
groupshared uint previous[PARTICLES][CLOTH_CANDIDATES];
groupshared uint previous_solids[PARTICLES][SOLID_CANDIDATES][2];

float merged_keys_at(uint slot, uint lane, uint k) {
    return shared_load(__getAddress(merged_keys[slot][lane][k]));
}

void set_merged_keys(uint slot, uint lane, uint k, float value) {
    shared_store(__getAddress(merged_keys[slot][lane][k]), value);
}

uint merged_ids_at(uint slot, uint lane, uint k) {
    return shared_load(__getAddress(merged_ids[slot][lane][k]));
}

void set_merged_ids(uint slot, uint lane, uint k, uint value) {
    shared_store(__getAddress(merged_ids[slot][lane][k]), value);
}

float collider_keys_at(uint slot, uint lane, uint k) {
    return shared_load(__getAddress(collider_keys[slot][lane][k]));
}

void set_collider_keys(uint slot, uint lane, uint k, float value) {
    shared_store(__getAddress(collider_keys[slot][lane][k]), value);
}

uint collider_ids_at(uint slot, uint lane, uint k) {
    return shared_load(__getAddress(collider_ids[slot][lane][k]));
}

void set_collider_ids(uint slot, uint lane, uint k, uint value) {
    shared_store(__getAddress(collider_ids[slot][lane][k]), value);
}

uint previous_at(uint slot, uint k) {
    return shared_load(__getAddress(previous[slot][k]));
}

void set_previous(uint slot, uint k, uint value) {
    shared_store(__getAddress(previous[slot][k]), value);
}

uint remembered_exit(uint slot, uint collider) {
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        uint word = shared_load(__getAddress(previous_solids[slot][k][0]));
        if (collider != NO_COLLIDER && (word & NO_COLLIDER) == collider) {
            return shared_load(__getAddress(previous_solids[slot][k][1]));
        }
    }
    return NONE;
}

struct Push {
    Jobs jobs;
    uint job;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

static const float SAME_SHEET = 0.02;
static const float HELD_REACH = 0.04;
static const uint MAX_CELLS = 4u;
static const float TRAVEL_MARGIN = 0.002;
static const float MAX_PROBE_TRAVEL = 0.06;
static const float INNER_MARGIN = 0.018;
static const float INNER_KEY_BONUS = 0.012;
static const float INNER_REST_RANGE = 0.06;
static const float BEHIND_REACH = 0.012;
static const float OUTSIDE_LATER = 1.0;
static const float HELD_NEARER = 0.004;
static Job job;
static uint own;

static float body_keys[BODY_CANDIDATES];
static uint body_ids[BODY_CANDIDATES];
static float cloth_keys[CLOTH_CANDIDATES];
static uint cloth_ids[CLOTH_CANDIDATES];
static float solid_keys[SOLID_CANDIDATES];
static uint solid_ids[SOLID_CANDIDATES];

bool earlier(float key, uint id, float other_key, uint other_id) {
    return key < other_key || (key == other_key && id < other_id);
}

void keep_body(float key, uint id) {
    [ForceUnroll]
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        bool repeated = id == body_ids[k];
        bool before = key < body_keys[k] || (key == body_keys[k] && id < body_ids[k]);
        float kept_key = body_keys[k];
        uint kept_id = body_ids[k];
        body_keys[k] = before ? key : kept_key;
        body_ids[k] = before ? id : kept_id;
        key = repeated ? FOREVER : (before ? kept_key : key);
        id = repeated ? NONE : (before ? kept_id : id);
    }
}

void keep_cloth(float key, uint id) {
    [ForceUnroll]
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        bool repeated = id == cloth_ids[k];
        bool before = key < cloth_keys[k] || (key == cloth_keys[k] && id < cloth_ids[k]);
        float kept_key = cloth_keys[k];
        uint kept_id = cloth_ids[k];
        cloth_keys[k] = before ? key : kept_key;
        cloth_ids[k] = before ? id : kept_id;
        key = repeated ? FOREVER : (before ? kept_key : key);
        id = repeated ? NONE : (before ? kept_id : id);
    }
}

void keep_solid(float key, uint id) {
    [ForceUnroll]
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        bool repeated = id == solid_ids[k];
        bool before = key < solid_keys[k] || (key == solid_keys[k] && id < solid_ids[k]);
        float kept_key = solid_keys[k];
        uint kept_id = solid_ids[k];
        solid_keys[k] = before ? key : kept_key;
        solid_ids[k] = before ? id : kept_id;
        key = repeated ? FOREVER : (before ? kept_key : key);
        id = repeated ? NO_COLLIDER : (before ? kept_id : id);
    }
}

void cloth_corners(uint figure, uint triangle, out float3 a, out float3 b, out float3 c, out uint4 corners) {
    ReadVec4s start = job.figures[figure].step_start;
    corners = job.figures[figure].triangles[triangle];
    a = start[corners.x].xyz;
    b = start[corners.y].xyz;
    c = start[corners.z].xyz;
}

bool neighbouring(uint i, uint4 corners) {
    if (corners.x == i || corners.y == i || corners.z == i) {
        return true;
    }
    uint to = job.incident_starts[i + 1u];
    for (uint at = job.incident_starts[i]; at < to; ++at) {
        uint4 near = job.triangles[job.incident[at]];
        if (any(near.xyzz == corners.xxxx) || any(near.xyzz == corners.yyyy)
            || any(near.xyzz == corners.zzzz)) {
            return true;
        }
    }
    return false;
}

uint previous_bits(uint slot, uint id) {
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        uint entry = previous_at(slot, k);
        if (entry != NONE && (entry & OBSTACLE_MASK) == id) {
            return (entry & REMEMBERED) != 0u ? entry & (ABOVE | REMEMBERED) : NONE;
        }
    }
    return NONE;
}

bool held_before(uint slot, uint id) {
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        uint entry = previous_at(slot, k);
        if (entry != NONE && (entry & OBSTACLE_MASK) == id) {
            return true;
        }
    }
    return false;
}

float body_eval(float3 x, float3 x_end, uint figure, uint index) {
    float3 a0;
    float3 b0;
    float3 c0;
    float3 a1;
    float3 b1;
    float3 c1;
    body_endpoints(job.figures, figure, index, a0, b0, c0, a1, b1, c1);
    Closest start = closest_on_triangle(x, a0, b0, c0);
    float3 n0 = face_normal(a0, b0, c0);
    if (start.face && dot(x - a0, n0) < -BEHIND_REACH) {
        return FOREVER;
    }
    float3 third = float3(1.0 / 3.0);
    float3 from = x - (a0 + b0 + c0) * third;
    float3 drift = (x_end - x) - ((a1 + b1 + c1) - (a0 + b0 + c0)) * third;
    float drift_squared = dot(drift, drift);
    float nearest = drift_squared > 1.0e-12 ? clamp(-dot(from, drift) / drift_squared, 0.0, 1.0) : 0.0;
    float3 xm = lerp(x, x_end, nearest);
    float3 am = lerp(a0, a1, nearest);
    float3 bm = lerp(b0, b1, nearest);
    float3 cm = lerp(c0, c1, nearest);
    float d = min(distance(x, start.point), distance(x_end, closest_on_triangle(x_end, a1, b1, c1).point));
    return min(d, distance(xm, closest_on_triangle(xm, am, bm, cm).point));
}

struct Query {
    float3 x;
    float3 x_end;
    float3 rest;
    uint particle;
    float body_reach;
    float cloth_reach;
    float inner_reach;
    float thick;
    bool is_sheet;
    bool layered_sheet;
    bool self_colliding;
    uint sheet;
    uint2 layer_triangles;
    uint outside;
    uint slot;
};

float3 swept_end(uint particle, float3 start_pos) {
    return start_pos + clamp_length(job.step_motion[particle].xyz * job.step.w, MAX_SWEEP_STEP);
}

float layer_cloth_eval(float3 x, float3 x_end, uint4 corners, out float key) {
    float3 a0 = job.step_start[corners.x].xyz;
    float3 b0 = job.step_start[corners.y].xyz;
    float3 c0 = job.step_start[corners.z].xyz;
    float3 a1 = swept_end(corners.x, a0);
    float3 b1 = swept_end(corners.y, b0);
    float3 c1 = swept_end(corners.z, c0);
    float d = min(distance(x, closest_on_triangle(x, a0, b0, c0).point),
        distance(x_end, closest_on_triangle(x_end, a1, b1, c1).point));
    float3 xm = 0.5 * (x + x_end);
    d = min(d, distance(xm, closest_on_triangle(xm, 0.5 * (a0 + a1), 0.5 * (b0 + b1), 0.5 * (c0 + c1)).point));
    ReadVec4s rest = job.rest;
    float2 relief = corner_relief(rest, corners);
    float cover = max(relief.x, relief.y);
    key = d - INNER_KEY_BONUS;
    return d - cover;
}

void offer_layer(float3 x, float3 x_end, uint4 corners, uint id, float reach) {
    float key;
    float d = layer_cloth_eval(x, x_end, corners, key);
    if (d <= reach && earlier(key, id, cloth_keys[CLOTH_CANDIDATES - 1u], cloth_ids[CLOTH_CANDIDATES - 1u])) {
        keep_cloth(key, id);
    }
}

void hold_previous_layer(float3 x, float3 x_end, uint entry, uint inner, float reach) {
    if (entry == NONE) {
        return;
    }
    uint id = entry & OBSTACLE_MASK;
    uint index = obstacle_index(id);
    if (!obstacle_is_cloth(id) || obstacle_figure(id) != own || index >= inner) {
        return;
    }
    uint4 corners = job.triangles[index];
    if (job.pieces[corners.w].contact.x < 0.5) {
        return;
    }
    offer_layer(x, x_end, corners, id, reach);
}

void consider(Query q, uint id) {
    uint figure = obstacle_figure(id);
    uint index = obstacle_index(id);
    if (!obstacle_is_cloth(id)) {
        if (q.body_reach < 0.0) {
            return;
        }
        float d = body_eval(q.x, q.x_end, figure, index);
        bool outside = q.outside != 0u && figure == own && limb_outside(q.outside, job.body_triangles[index].w >> 1u);
        float key = outside ? d + OUTSIDE_LATER : d;
        if (d <= q.body_reach && earlier(key, id, body_keys[BODY_CANDIDATES - 1u], body_ids[BODY_CANDIDATES - 1u])) {
            keep_body(key, id);
        }
        return;
    }
    if (q.cloth_reach < 0.0) {
        return;
    }
    bool own_inner = figure == own && index < q.layer_triangles.x;
    bool own_outer = figure == own && index >= q.layer_triangles.y;
    bool own_beside = figure == own && !own_inner && !own_outer;
    if (own_outer || (own_beside && !q.self_colliding)) {
        return;
    }
    uint4 corners = job.figures[figure].triangles[index];
    if (own_beside && job.pieces[corners.w].contact.y < 0.5) {
        return;
    }
    if (own_inner && q.is_sheet && job.pieces[corners.w].contact.x > 0.5) {
        offer_layer(q.x, q.x_end, corners, id, q.inner_reach);
        return;
    }
    float3 a;
    float3 b;
    float3 c;
    cloth_corners(figure, index, a, b, c, corners);
    float d = distance(q.x, closest_on_triangle(q.x, a, b, c).point);
    if (own_beside && held_before(q.slot, id)) {
        d -= HELD_NEARER;
    }
    if (!own_beside) {
        ReadVec4s rest = job.figures[figure].rest;
        float2 relief = corner_relief(rest, corners);
        d -= max(relief.x, relief.y);
    }
    if (d > q.cloth_reach || !earlier(d, id, cloth_keys[CLOTH_CANDIDATES - 1u], cloth_ids[CLOTH_CANDIDATES - 1u])) {
        return;
    }
    if (own_beside) {
        if (neighbouring(q.particle, corners)) {
            return;
        }
        float3 ra = job.rest[corners.x].xyz;
        float3 rb = job.rest[corners.y].xyz;
        float3 rc = job.rest[corners.z].xyz;
        float apart = job.traits[corners.x].d.y == q.sheet ? SAME_SHEET : SNUG_LAYERS * q.thick;
        if (distance(q.rest, closest_on_triangle(q.rest, ra, rb, rc).point) < apart) {
            return;
        }
    }
    keep_cloth(d, id);
}

bool own_inner_layer(Query q, uint id) {
    return obstacle_figure(id) == own && obstacle_index(id) < q.layer_triangles.x;
}

void walk(Query q, uint lane) {
    float cloth_walk = q.layered_sheet ? q.inner_reach : q.cloth_reach;
    float reach = max(q.body_reach, cloth_walk);
    float3 x_min = min(q.x, q.x_end);
    float3 x_max = max(q.x, q.x_end);
    float3 x_mid = 0.5 * (q.x + q.x_end);
    float half_span = 0.5 * distance(q.x, q.x_end);
    uint seen = 0u;
    for (uint level = 0u; level < LEVELS; ++level) {
        int3 low = grid_cell(x_min - float3(reach), level);
        int3 high = min(grid_cell(x_max + float3(reach), level), low + int3(MAX_CELLS - 1u));
        for (int cz = low.z; cz <= high.z; ++cz) {
            for (int cy = low.y; cy <= high.y; ++cy) {
                for (int cx = low.x; cx <= high.x; ++cx) {
                    uint cell = grid_hash(int3(cx, cy, cz), level);
                    uint start = job.cells[cell];
                    uint end = job.cells[cell + 1u];
                    uint offset = (lane + LANES - seen % LANES) % LANES;
                    for (uint e = start + offset; e < end; e += LANES) {
                        float4 sphere = job.spheres[e];
                        float apart = distance(x_mid, sphere.xyz) - abs(sphere.w) - half_span;
                        if (sphere.w >= 0.0) {
                            if (apart <= q.body_reach) {
                                consider(q, job.items[e]);
                            }
                        } else if (apart <= cloth_walk) {
                            uint item = job.items[e];
                            if (apart <= q.cloth_reach || own_inner_layer(q, item)) {
                                consider(q, item);
                            }
                        }
                    }
                    seen += end - start;
                }
            }
        }
    }
    uint large = min(job.large[0], LARGE_OBSTACLES);
    for (uint k = lane; k < large; k += LANES) {
        consider(q, job.large[1u + k]);
    }
}

uint layered_side(uint i, uint cloth, uint4 corners, Piece piece, float thick) {
    if (obstacle_figure(cloth) != own) {
        return NONE;
    }
    if (obstacle_index(cloth) >= piece.layer_triangles.x) {
        return NONE;
    }
    Snug snug = snug_layer(job.rest, corners, job.rest[i].xyz, thick);
    bool sheets = piece.contact.x > 0.5 && job.pieces[corners.w].contact.x > 0.5;
    if (snug.in_range || (snug.valid && sheets && snug.rest_distance < INNER_REST_RANGE)) {
        return REMEMBERED | (snug.above ? ABOVE : 0u);
    }
    return NONE;
}

float rest_gap(uint id, float3 rest, float radius, float gap) {
    if (obstacle_figure(id) != own) {
        return radius;
    }
    uint4 corners = job.body_triangles[obstacle_index(id)];
    float3 a = job.body_rest[corners.x].xyz;
    float3 b = job.body_rest[corners.y].xyz;
    float3 c = job.body_rest[corners.z].xyz;
    Closest closest = closest_on_triangle(rest, a, b, c);
    float apart = distance(rest, closest.point);
    bool behind = closest.face && dot(rest - a, face_normal(a, b, c)) < 0.0;
    return min(gap, behind ? -apart : apart);
}

uint2 solid_words(uint collider, float3 x, float3 x_end) {
    if (collider == NO_COLLIDER) {
        return uint2(NONE);
    }
    uint4 shape = job.colliders_from[collider].shape;
    float keys[SOLID_PLANES];
    uint planes[SOLID_PLANES];
    [ForceUnroll]
    for (uint k = 0u; k < SOLID_PLANES; ++k) {
        keys[k] = -FOREVER;
        planes[k] = 0u;
    }
    uint count = is_capsule(shape) ? 0u : shape.z;
    for (uint p = 0u; p < count; ++p) {
        float4 from = job.planes_from[shape.y + p];
        float4 to = job.planes_to[shape.y + p];
        float key = max(dot(from.xyz, x) - from.w, dot(to.xyz, x_end) - to.w);
        uint plane = p;
        [ForceUnroll]
        for (uint k = 0u; k < SOLID_PLANES; ++k) {
            bool before = key > keys[k];
            float kept_key = keys[k];
            uint kept_plane = planes[k];
            keys[k] = before ? key : kept_key;
            planes[k] = before ? plane : kept_plane;
            key = before ? kept_key : key;
            plane = before ? kept_plane : plane;
        }
    }
    return uint2(collider | (planes[0] << 16u) | (planes[1] << 24u), planes[2] | (planes[3] << 8u));
}

void share(uint slot, uint lane) {
    [ForceUnroll]
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        set_collider_keys(slot, lane, k, solid_keys[k]);
        set_collider_ids(slot, lane, k, solid_ids[k]);
    }
    [ForceUnroll]
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        set_merged_keys(slot, lane, k, body_keys[k]);
        set_merged_ids(slot, lane, k, body_ids[k]);
    }
    [ForceUnroll]
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        set_merged_keys(slot, lane, BODY_CANDIDATES + k, cloth_keys[k]);
        set_merged_ids(slot, lane, BODY_CANDIDATES + k, cloth_ids[k]);
    }
}

void gather(uint slot, uint other) {
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        if (collider_ids_at(slot, other, k) != NO_COLLIDER) {
            keep_solid(collider_keys_at(slot, other, k), collider_ids_at(slot, other, k));
        }
    }
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        uint id = merged_ids_at(slot, other, k);
        if (id != NONE) {
            keep_body(merged_keys_at(slot, other, k), id);
        }
    }
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        uint id = merged_ids_at(slot, other, BODY_CANDIDATES + k);
        if (id != NONE) {
            keep_cloth(merged_keys_at(slot, other, BODY_CANDIDATES + k), id);
        }
    }
}

void merge(uint slot, uint lane) {
    for (uint stride = 1u; stride < LANES; stride *= 2u) {
        share(slot, lane);
        group_barrier();
        if ((lane & (2u * stride - 1u)) == 0u) {
            gather(slot, lane + stride);
        }
        group_barrier();
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 local : SV_GroupThreadID, uint3 group : SV_GroupID) {
    job = pc.jobs[pc.job];
    own = job.figure.x;
    uint slot = local.x / LANES;
    uint lane = local.x % LANES;
    uint i = group.x * PARTICLES + slot;
    bool present = i < job.range.y;
    Trait trait = {};
    bool searching = false;
    float3 x = float3(0.0);
    float3 x_end = float3(0.0);
    float radius = -1.0;
    [ForceUnroll]
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        body_keys[k] = FOREVER;
        body_ids[k] = NONE;
    }
    [ForceUnroll]
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        cloth_keys[k] = FOREVER;
        cloth_ids[k] = NONE;
    }
    [ForceUnroll]
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        solid_keys[k] = FOREVER;
        solid_ids[k] = NO_COLLIDER;
    }
    Piece piece = {};
    float4 own_rest = float4(0.0);
    uint base = i * CONTACT_WORDS;
    bool body_lane = lane < BODY_CANDIDATES;
    if (present) {
        trait = job.traits[i];
        searching = !sewn_on(trait.a.x, trait.f.w, job.pieces[trait.d.x].grab.y, job.velocities[i]);
        if (lane < CLOTH_CANDIDATES) {
            set_previous(slot, lane, job.contacts[base + CLOTH_WORD + lane]);
        }
        if (lane < SOLID_CANDIDATES) {
            shared_store(__getAddress(previous_solids[slot][lane][0]), job.contacts[base + SOLID_WORD + lane]);
            shared_store(__getAddress(previous_solids[slot][lane][1]), job.contacts[base + SOLID_WORD + 2u * SOLID_CANDIDATES + lane]);
        }
    }
    group_barrier();
    if (searching) {
        x = job.step_start[i].xyz;
        piece = job.pieces[trait.d.x];
        radius = trait.b.w;
        float thick = trait.b.z;
        float3 vel = job.velocities[i].xyz;
        float speed = length(vel);
        float step_len = speed * job.step.w;
        float3 step_move = vel * job.step.w;
        x_end = step_len > MAX_SWEEP_STEP ? x + step_move * (MAX_SWEEP_STEP / step_len) : x + step_move;
        float travel = min(step_len + TRAVEL_MARGIN, MAX_PROBE_TRAVEL);
        bool is_sheet = piece.contact.x > 0.5;
        bool layered_sheet = is_sheet && piece.layer_triangles.x > 0u;
        float body_reach = radius < 0.0 ? -1.0 : radius + BAND + travel;
        float cloth_reach = thick < 0.0 ? -1.0 : max(thick, radius) + 0.5 * BAND + travel;
        own_rest = job.rest[i];
        float relief = max(relief_above(own_rest), relief_below(own_rest));
        float inner_reach = thick < 0.0 ? -1.0 : max(cloth_reach, thick + BAND + INNER_MARGIN + travel + relief);
        walk(Query(x, x_end, own_rest.xyz, i, body_reach, cloth_reach, inner_reach, thick, is_sheet, layered_sheet, piece.contact.y > 0.5, trait.d.y, piece.layer_triangles.xy, piece.layer_triangles.z, slot), lane);
        if (layered_sheet && lane < CLOTH_CANDIDATES) {
            hold_previous_layer(x, x_end, previous_at(slot, lane), piece.layer_triangles.x, inner_reach + HELD_REACH);
        }
        if (radius >= 0.0) {
            for (uint k = lane; k < job.figure.y; k += LANES) {
                float enough = min(solid_keys[SOLID_CANDIDATES - 1u], body_reach);
                float d0 = collider_distance_past(job.colliders_from[k], job.planes_from, x, enough).x;
                float d1 = collider_distance_past(job.colliders_to[k], job.planes_to, x_end, min(enough, d0)).x;
                if (min(d0, d1) <= body_reach) {
                    bool outside = limb_outside(piece.layer_triangles.z, job.colliders_from[k].shape.x >> SHAPE_LIMB);
                    keep_solid(outside ? min(d0, d1) + OUTSIDE_LATER : min(d0, d1), k);
                }
            }
        }
    }
    merge(slot, lane);
    if (lane == 0u) {
        share(slot, 0u);
    }
    group_barrier();
    uint id = searching && body_lane ? merged_ids_at(slot, 0, lane) : NONE;
    if (id != NONE) {
        float3 a0;
        float3 b0;
        float3 c0;
        float3 a1;
        float3 b1;
        float3 c1;
        body_endpoints(job.figures, obstacle_figure(id), obstacle_index(id), a0, b0, c0, a1, b1, c1);
        bool front = dot(x - a0, face_normal(a0, b0, c0)) >= 0.0;
        job.contacts[base + lane] = id | REMEMBERED | (front ? ABOVE : 0u);
        uint at = (i * BODY_CANDIDATES + lane) * GEOMETRY_VECS;
        job.geometry[at] = float4(a0, b0.x);
        job.geometry[at + 1u] = float4(b0.yz, c0.xy);
        job.geometry[at + 2u] = float4(c0.z, a1);
        job.geometry[at + 3u] = float4(b1, c1.x);
        uint face = job.figures[obstacle_figure(id)].body_triangles[obstacle_index(id)].w;
        bool outside = obstacle_figure(id) == own && limb_outside(piece.layer_triangles.z, face >> 1u);
        uint kind = (face & CLOSED_FACE) | (outside ? OUTSIDE_FACE : 0u);
        job.geometry[at + 4u] = float4(c1.yz, rest_gap(id, own_rest.xyz, radius, trait.e.w), float(kind));
    } else if (searching && body_lane) {
        job.contacts[base + lane] = NONE;
    }
    if (searching && lane < SOLID_CANDIDATES) {
        uint collider = radius >= 0.0 ? collider_ids_at(slot, 0, lane) : NO_COLLIDER;
        uint2 words = solid_words(collider, x, x_end);
        if (collider != NO_COLLIDER && limb_outside(piece.layer_triangles.z, job.colliders_from[collider].shape.x >> SHAPE_LIMB)) {
            words.y |= OUTSIDE_SOLID;
        }
        job.contacts[base + SOLID_WORD + lane] = words.x;
        job.contacts[base + SOLID_WORD + SOLID_CANDIDATES + lane] = words.y;
        job.contacts[base + SOLID_WORD + 2u * SOLID_CANDIDATES + lane] = remembered_exit(slot, collider);
    }
    bool tangled = false;
    if (searching && lane < CLOTH_CANDIDATES) {
        uint cloth = merged_ids_at(slot, 0, BODY_CANDIDATES + lane);
        if (cloth != NONE) {
            float3 a;
            float3 b;
            float3 c;
            uint4 corners;
            cloth_corners(obstacle_figure(cloth), obstacle_index(cloth), a, b, c, corners);
            float3 n = face_normal(a, b, c);
            float d = dot(x - a, n);
            uint flagged = job.contacts[base + FLAG_WORD];
            bool released = flagged != NONE && (flagged & TANGLED) != 0u;
            uint bits = layered_side(i, cloth, corners, piece, trait.b.z);
            if (bits == NONE && !released) {
                bits = previous_bits(slot, cloth);
            }
            if (bits == NONE) {
                bits = closest_on_triangle(x, a, b, c).face ? (REMEMBERED | (d >= 0.0 ? ABOVE : 0u)) : 0u;
            }
            uint idx = obstacle_index(cloth);
            bool layered_pair = obstacle_figure(cloth) == own
                && idx < piece.layer_triangles.x
                && piece.contact.x > 0.5
                && job.pieces[corners.w].contact.x > 0.5;
            if (obstacle_figure(cloth) == own && !layered_pair) {
                uint to = job.incident_starts[i + 1u];
                for (uint at = job.incident_starts[i]; at < to && !tangled; ++at) {
                    uint4 near = job.triangles[job.incident[at]];
                    uint others[3] = { near.x, near.y, near.z };
                    for (uint m = 0u; m < 3u; ++m) {
                        if (others[m] != i && segment_crosses(x, job.step_start[others[m]].xyz, a, b, c)) {
                            tangled = true;
                        }
                    }
                }
            }
            cloth |= bits;
        }
        job.contacts[base + CLOTH_WORD + lane] = cloth;
    }
    group_barrier();
    set_merged_ids(slot, lane, 0, tangled ? 1u : 0u);
    sync();
    if (!present || lane != 0u) {
        return;
    }
    if (!searching) {
        for (uint k = 0u; k < CONTACT_WORDS; ++k) {
            job.contacts[base + k] = NONE;
        }
        for (uint k = 0u; k < NEAREST_WORDS; ++k) {
            job.nearest[NEAREST_WORDS * i + k] = NONE;
        }
        return;
    }
    uint nearest_count = 0u;
    bool knotted = false;
    for (uint k = 0u; k < LANES; ++k) {
        uint entry = k < BODY_CANDIDATES ? job.contacts[base + k] : NONE;
        bool facing = entry != NONE && (entry & ABOVE) != 0u;
        if (facing && obstacle_figure(entry) == own && nearest_count < BODY_NEAREST) {
            job.nearest[NEAREST_WORDS * i + nearest_count] = entry;
            nearest_count += 1u;
        }
        knotted = knotted || merged_ids_at(slot, k, 0) != 0u;
    }
    job.contacts[base + FLAG_WORD] = knotted ? TANGLED : 0u;
    for (uint k = nearest_count; k < BODY_NEAREST; ++k) {
        job.nearest[NEAREST_WORDS * i + k] = NONE;
    }
    job.nearest[NEAREST_WORDS * i + COLLIDER_NEAREST] = solid_ids[0] | (solid_ids[1] << 16u);
}

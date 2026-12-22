implementing solve;

[ForceInline]
float4 turned_by(float3 axis, float angle, float4 q) {
    float half = 0.5 * angle;
    float4 turn = float4(axis * sin(half), cos(half));
    float4 product = float4(
        turn.w * q.xyz + q.w * turn.xyz + cross(turn.xyz, q.xyz),
        turn.w * q.w - dot(turn.xyz, q.xyz));
    return normalize(product);
}

[ForceInline]
void fit(uint b, bool at_start, uint rounds, float h) {
    Bend bend = job.bends[b];
    uint cornered = bend.ids.w == NONE ? 3u : 4u;
    uint last = cornered == 4u ? bend.ids.w : bend.ids.z;
    float3 corners[4];
    if (at_start) {
        corners[0] = began(bend.ids.x);
        corners[1] = began(bend.ids.y);
        corners[2] = began(bend.ids.z);
        corners[3] = began(last);
    } else {
        corners[0] = position(bend.ids.x);
        corners[1] = position(bend.ids.y);
        corners[2] = position(bend.ids.z);
        corners[3] = position(last);
    }
    float3 centre = corners[0] + corners[1] + corners[2];
    centre = cornered == 4u ? 0.25 * (centre + corners[3]) : centre / 3.0;
    float3 spread_x = float3(0.0);
    float3 spread_y = float3(0.0);
    float3 spread_z = float3(0.0);
    for (uint k = 0u; k < cornered; ++k) {
        float3 away = corners[k] - centre;
        float3 rest = bend.rest[k].xyz;
        spread_x += away * rest.x;
        spread_y += away * rest.y;
        spread_z += away * rest.z;
    }
    float4 q = job.turns[b];
    if (!(dot(q, q) > 0.5)) {
        q = float4(0.0, 0.0, 0.0, 1.0);
        rounds = COLD_FIT_ROUNDS;
    }
    for (uint round = 0u; round < rounds; ++round) {
        float3 axis_x = quat_rotate(q, float3(1.0, 0.0, 0.0));
        float3 axis_y = quat_rotate(q, float3(0.0, 1.0, 0.0));
        float3 axis_z = quat_rotate(q, float3(0.0, 0.0, 1.0));
        float3 twist = cross(axis_x, spread_x) + cross(axis_y, spread_y) + cross(axis_z, spread_z);
        float aligned = abs(dot(axis_x, spread_x) + dot(axis_y, spread_y) + dot(axis_z, spread_z)) + 1.0e-12;
        float3 omega = twist / aligned;
        float angle = length(omega);
        if (!(angle > 1.0e-7)) {
            break;
        }
        q = turned_by(omega / angle, angle, q);
    }
    float4 carried = q;
    if (at_start) {
        uint piece = PIECE_VECS * asuint(job.trait_vecs[TRAIT_VECS * bend.ids.x + 3u].x);
        float4 turn = job.piece_vecs[piece + PIECE_TURN];
        float share = lerp(job.piece_vecs[piece].w, 1.0, job.trait_vecs[TRAIT_VECS * bend.ids.x + 2u].x);
        carried = turned_by(turn.xyz, turn.w * share / float(job.steps.x), q);
    }
    job.turns[b] = carried;
    uint half = at_start ? 1u : 0u;
    uint slots[4] = { bend.slots.x, bend.slots.y, bend.slots.z, bend.slots.w };
    float damping[4] = { bend.damping.x, bend.damping.y, bend.damping.z, bend.damping.w };
    for (uint k = 0u; k < cornered; ++k) {
        float4 rest = bend.rest[k];
        float damped_rate = damping[k] / h;
        float held_by = at_start ? damped_rate : rest.w + damped_rate;
        job.goals[GOAL_VECS * slots[k] + half] = float4(centre + quat_rotate(q, rest.xyz), held_by);
    }
}

[ForceInline]
void fits(bool at_start, float h) {
    uint from = job.bends_range.x;
    uint to = from + job.bends_range.y;
    uint rounds = at_start ? START_FIT_ROUNDS : FIT_ROUNDS;
    for (uint b = from + lane; b < to; b += THREADS) {
        fit(b, at_start, rounds, h);
    }
}

struct Foot {
    float3 point;
    float3 weights;
};

[ForceInline]
Foot foot_on_triangle(float3 p, float3 a, float3 b, float3 c) {
    float3 ab = b - a;
    float3 ac = c - a;
    float3 bc = c - b;
    float3 ap = p - a;
    float d00 = dot(ab, ab);
    float d01 = dot(ab, ac);
    float d11 = dot(ac, ac);
    float d20 = dot(ap, ab);
    float d21 = dot(ap, ac);
    float scale = 1.0 / max(d00 * d11 - d01 * d01, 1.0e-30);
    float v = (d11 * d20 - d01 * d21) * scale;
    float w = (d00 * d21 - d01 * d20) * scale;
    float3 inside = float3(1.0 - v - w, v, w);
    float along_ab = clamp(d20 / max(d00, 1.0e-30), 0.0, 1.0);
    float along_ac = clamp(d21 / max(d11, 1.0e-30), 0.0, 1.0);
    float along_bc = clamp(dot(p - b, bc) / max(dot(bc, bc), 1.0e-30), 0.0, 1.0);
    float3 on_ab = a + ab * along_ab;
    float3 on_ac = a + ac * along_ac;
    float3 on_bc = b + bc * along_bc;
    float far_ab = dot(p - on_ab, p - on_ab);
    float far_ac = dot(p - on_ac, p - on_ac);
    float far_bc = dot(p - on_bc, p - on_bc);
    Foot nearest = Foot(on_bc, float3(0.0, 1.0 - along_bc, along_bc));
    float least = far_bc;
    if (far_ac <= least) {
        nearest = Foot(on_ac, float3(1.0 - along_ac, 0.0, along_ac));
        least = far_ac;
    }
    if (far_ab <= least) {
        nearest = Foot(on_ab, float3(1.0 - along_ab, along_ab, 0.0));
    }
    if (all(inside >= float3(0.0))) {
        nearest = Foot(p, inside);
    }
    return nearest;
}

struct Law {
    float penalty;
    float grip;
    bool presses;
    float share;
};

static const Law FIRM = Law(HARD_PENALTY, 1.0, false, 1.0);
static const Law PRESSER = Law(PRESS_PENALTY, 0.0, true, 1.0);
static const Law FOLD = Law(FOLD_PENALTY, 1.0, false, 0.5);

struct Sight {
    float3 normal;
    float reach;
    float4 plane;
    float4 moved;
    uint side;
    Law law;
};

static const uint UNSEEN = 0u;
static const uint FRONT = 1u;
static const uint BEHIND = 2u;

[ForceInline]
Sight unseen() {
    Sight sight;
    sight.normal = float3(0.0);
    sight.reach = FOREVER;
    sight.plane = float4(0.0);
    sight.moved = float4(0.0);
    sight.side = UNSEEN;
    sight.law = FIRM;
    return sight;
}

[ForceInline]
float sunk_code(float clear) {
    return 1.0 - min(clear, 0.0);
}

[ForceInline]
Sight sight_on(float3 a, float3 b, float3 c, float3 a_end, float3 b_end, float3 c_end, float gap, float side, float behind, float3 start) {
    Sight sight = unseen();
    float3 normal = side * face_normal(a, b, c);
    float3 normal_end = side * face_normal(a_end, b_end, c_end);
    if (any(normal != float3(0.0)) && any(normal_end != float3(0.0))) {
        float height = dot(normal, start - a);
        float3 foot = start - normal * height;
        Foot closest = foot_on_triangle(foot, a, b, c);
        float3 point_end = closest.weights.x * a_end + closest.weights.y * b_end + closest.weights.z * c_end;
        float3 beside = foot - closest.point;
        sight.normal = normal;
        if (height >= 0.0) {
            float3 away = start - closest.point;
            float apart = length(away);
            float3 along = normalize(b - a);
            float3 along_end = normalize(b_end - a_end);
            float3 facing = apart > 1.0e-6 ? away / apart : normal;
            float3 facing_end = dot(facing, along) * along_end
                + dot(facing, cross(normal, along)) * cross(normal_end, along_end)
                + dot(facing, normal) * normal_end;
            sight.side = apart < gap + SKIN ? FRONT : UNSEEN;
            sight.reach = apart;
            sight.plane = float4(facing_end, dot(facing_end, point_end) + gap);
            sight.moved = float4(point_end - closest.point, sunk_code(apart - gap));
        } else if (all(beside == float3(0.0)) && height > -behind) {
            sight.side = BEHIND;
            sight.reach = -height;
            sight.plane = float4(normal_end, dot(normal_end, point_end) + gap);
            sight.moved = float4(point_end - closest.point, sunk_code(height - gap));
        }
    }
    return sight;
}

[ForceInline]
Sight sight_of(uint i, uint k, bool liftable, float3 inward, float3 start, float before, float alpha) {
    uint at = (i * BODY_CANDIDATES + k) * GEOMETRY_VECS;
    float4 g0 = job.geometry[at];
    float4 g1 = job.geometry[at + 1u];
    float4 g2 = job.geometry[at + 2u];
    float4 g3 = job.geometry[at + 3u];
    float4 g4 = job.geometry[at + 4u];
    float3 a0 = g0.xyz;
    float3 b0 = float3(g0.w, g1.xy);
    float3 c0 = float3(g1.zw, g2.x);
    float3 a1 = g2.yzw;
    float3 b1 = g3.xyz;
    float3 c1 = float3(g3.w, g4.xy);
    float gap = g4.z;
    uint kind = uint(g4.w);
    Sight sight = sight_on(
        lerp(a0, a1, before), lerp(b0, b1, before), lerp(c0, c1, before),
        lerp(a0, a1, alpha), lerp(b0, b1, alpha), lerp(c0, c1, alpha),
        gap, 1.0, liftable && (kind & CLOSED_FACE) != 0u ? SUNK : 0.0, start);
    if ((kind & OUTSIDE_FACE) != 0u) {
        if (dot(sight.plane.xyz, inward) < PRESSING) {
            sight = unseen();
        }
        sight.law = PRESSER;
    }
    return sight;
}

struct Shadow {
    float enter;
    float exit;
    float along;
};

[ForceInline]
void shade(inout Shadow shadow, float3 centre, float radius, float along, float3 start, float3 inward) {
    float3 toward = centre - start;
    float ahead = dot(toward, inward);
    float beside = dot(toward, toward) - ahead * ahead;
    if (radius > 0.0 && beside < radius * radius) {
        float half = sqrt(radius * radius - beside);
        shadow.enter = min(shadow.enter, ahead - half);
        if (ahead + half > shadow.exit) {
            shadow.exit = ahead + half;
            shadow.along = along;
        }
    }
}

[ForceInline]
Shadow capsule_shadow(float3 a, float3 b, float2 radii, float gap, float3 start, float3 inward) {
    float3 axis = b - a;
    float3 toward = a - start;
    float axis_squared = dot(axis, axis);
    float lean = dot(axis, inward);
    float spread = axis_squared - lean * lean;
    float nearest = spread > 1.0e-6 * axis_squared
        ? clamp((lean * dot(toward, inward) - dot(axis, toward)) / spread, 0.0, 1.0)
        : 0.0;
    Shadow shadow = Shadow(FOREVER, -FOREVER, 0.0);
    shade(shadow, a + axis * nearest, lerp(radii.x, radii.y, nearest) + gap, nearest, start, inward);
    shade(shadow, a, radii.x + gap, 0.0, start, inward);
    shade(shadow, b, radii.y + gap, 1.0, start, inward);
    return shadow;
}

struct Solid {
    float4 plane;
    float4 moved;
    float3 exit;
    uint memory;
    bool inside;
    Law law;
};

[ForceInline]
Solid sight_of_solid(uint2 words, uint memory, float gap, float3 inward, float3 start, float before, float alpha) {
    bool outside = (words.y & OUTSIDE_SOLID) != 0u;
    Solid solid;
    solid.plane = float4(0.0);
    solid.moved = float4(0.0);
    solid.exit = float3(0.0);
    solid.memory = 0u;
    solid.inside = false;
    solid.law = outside ? PRESSER : FIRM;
    bool remembered = memory != 0u && memory != NONE;
    uint index = words.x & NO_COLLIDER;
    if (index != NO_COLLIDER) {
        Collider from = job.colliders_from[index];
        Collider to = job.colliders_to[index];
        if (is_capsule(from.shape)) {
            float2 radii = float2(from.start.w, from.end.w);
            float3 a = lerp(from.start.xyz, to.start.xyz, before);
            float3 b = lerp(from.end.xyz, to.end.xyz, before);
            float3 a_end = lerp(from.start.xyz, to.start.xyz, alpha);
            float3 b_end = lerp(from.end.xyz, to.end.xyz, alpha);
            float3 axis = b - a;
            float3 axis_end = b_end - a_end;
            float spans = dot(axis, axis) * dot(axis_end, axis_end);
            float3 turn = spans > 1.0e-24 ? cross(axis, axis_end) * rsqrt(spans) : float3(0.0);
            if (outside) {
                Shadow shadow = capsule_shadow(a, b, radii, gap, start, inward);
                if (shadow.exit > 0.0 && shadow.enter < SKIN) {
                    float3 held = start - lerp(a, b, shadow.along);
                    float3 leaving = held + inward * shadow.exit;
                    float3 centre_end = lerp(a_end, b_end, shadow.along);
                    solid.plane = float4(inward, dot(inward, centre_end + leaving + cross(turn, leaving)));
                    solid.moved = float4(float3(0.0), sunk_code(-shadow.exit));
                }
                return solid;
            }
            float along = tapered_along(a, b, radii, start);
            float radius = lerp(radii.x, radii.y, along);
            float3 centre = lerp(a, b, along);
            float3 centre_end = lerp(a_end, b_end, along);
            float3 away = start - centre;
            float apart = length(away);
            solid.inside = apart - radius - gap < -ENTERED;
            float3 facing = apart > 1.0e-6 ? away / apart : float3(0.0, 1.0, 0.0);
            if (solid.inside && remembered) {
                facing = unpack_direction(memory);
            }
            float clear = dot(facing, away) - radius - gap;
            if (clear < SKIN) {
                float3 facing_end = normalize(facing + cross(turn, facing));
                solid.plane = float4(facing_end, dot(facing_end, centre_end) + radius + gap);
                solid.moved = float4(centre_end + away + cross(turn, away) - start, sunk_code(clear));
                solid.exit = facing;
                solid.memory = pack_direction(facing_end);
            }
        } else {
            float4 turn_to = dot(from.end, to.end) < 0.0 ? -to.end : to.end;
            float4 turned = normalize(lerp(from.end, turn_to, before));
            float4 turned_end = normalize(lerp(from.end, turn_to, alpha));
            float3 origin = lerp(from.start.xyz, to.start.xyz, before);
            float3 origin_end = lerp(from.start.xyz, to.start.xyz, alpha);
            float3 carried = origin_end + quat_rotate(turned_end, quat_rotate(float4(-turned.xyz, turned.w), start - origin));
            if (outside) {
                float enter = -FOREVER;
                float exit = FOREVER;
                bool beside = false;
                for (uint k = 0u; k < from.shape.z; ++k) {
                    float4 now = lerp(job.planes_from[from.shape.y + k], job.planes_to[from.shape.y + k], before);
                    float apart = dot(now.xyz, start) - now.w - gap;
                    float rate = dot(now.xyz, inward);
                    if (abs(rate) < 1.0e-6) {
                        beside = beside || apart > 0.0;
                    } else if (rate < 0.0) {
                        enter = max(enter, -apart / rate);
                    } else {
                        exit = min(exit, -apart / rate);
                    }
                }
                if (!beside && enter < exit && exit > 0.0 && enter < SKIN && exit < FOREVER) {
                    float3 leaving = quat_rotate(float4(-turned.xyz, turned.w), start + inward * exit - origin);
                    solid.plane = float4(inward, dot(inward, origin_end + quat_rotate(turned_end, leaving)));
                    solid.moved = float4(float3(0.0), sunk_code(-exit));
                }
                return solid;
            }
            uint picks[4] = { (words.x >> 16u) & 0xffu, words.x >> 24u, words.y & 0xffu, (words.y >> 8u) & 0xffu };
            float deepest = -FOREVER;
            uint pick = 0u;
            for (uint k = 0u; k < SOLID_PLANES; ++k) {
                float4 now = lerp(job.planes_from[from.shape.y + picks[k]], job.planes_to[from.shape.y + picks[k]], before);
                float depth = dot(now.xyz, start) - now.w;
                if (depth > deepest) {
                    deepest = depth;
                    pick = picks[k];
                }
            }
            solid.inside = deepest - gap < -ENTERED;
            if (solid.inside && remembered) {
                pick = min(memory - 1u, from.shape.z - 1u);
            }
            float4 plane_from = job.planes_from[from.shape.y + pick];
            float4 plane_to = job.planes_to[from.shape.y + pick];
            float4 now = lerp(plane_from, plane_to, before);
            float clear = dot(now.xyz, start) - now.w - gap;
            if (clear < SKIN) {
                float4 nearest = lerp(plane_from, plane_to, alpha);
                float scale = rsqrt(dot(nearest.xyz, nearest.xyz));
                solid.plane = float4(nearest.xyz * scale, nearest.w * scale + gap);
                solid.moved = float4(carried - start, sunk_code(clear));
                solid.exit = now.xyz;
                solid.memory = pick + 1u;
            }
        }
    }
    return solid;
}

struct Corner {
    float3 start;
    float3 end;
};

[ForceInline]
Corner cloth_corner(uint figure, uint particle, bool inner) {
    float h = job.step.x;
    if (figure == job.figure.x && mine(particle)) {
        float4 aim = job.aims[AIM_VECS * particle];
        float3 carried = job.starts[particle].xyz;
        float3 moving = inner ? job.velocities[particle].xyz * h : float3(0.0);
        return Corner(began(particle), aim.w == 0.0 ? aim.xyz : carried + moving);
    }
    Figure other = job.figures[figure];
    float3 x = other.substep_start[particle].xyz;
    float4 moving = other.substep_motion[particle];
    if (is_sewn(other.traits, other.pieces, particle, moving)) {
        return Corner(x, x + moving.xyz * h);
    }
    uint at = TRAIT_VECS * particle;
    uint piece = asuint(other.traits[at + 3u].x);
    Ride ride = ridden(other.pieces, piece, other.traits[at + 2u].x, x, moving.xyz);
    return Corner(x, ride.x + ride.v * h);
}

[ForceInline]
float layer_gap(uint4 corners, float4 own, float side, float thick) {
    float4 ra = job.rest[corners.x];
    float4 rb = job.rest[corners.y];
    float4 rc = job.rest[corners.z];
    Foot closest = foot_on_triangle(own.xyz, ra.xyz, rb.xyz, rc.xyz);
    bool above = side > 0.0;
    float cover = dot(closest.weights, float3(relief_on(ra, above), relief_on(rb, above), relief_on(rc, above)));
    float wanted = thick + cover + relief_below(own);
    float3 normal = face_normal(ra.xyz, rb.xyz, rc.xyz);
    float rest_gap = abs(dot(own.xyz - ra.xyz, normal));
    return min(wanted, max(rest_gap, 0.0));
}

[ForceInline]
Sight sight_of_cloth(uint i, uint entry, float thick, float spread, bool collides_with_self, uint inner_triangles, float3 start) {
    Sight sight = unseen();
    uint figure = obstacle_figure(entry);
    uint index = obstacle_index(entry);
    bool own = figure == job.figure.x;
    uint4 corners;
    if (own) {
        corners = job.triangles[index];
    } else {
        corners = job.figures[figure].triangles[index];
    }
    bool inner = own && index < inner_triangles;
    if (inner || collides_with_self) {
        Corner a = cloth_corner(figure, corners.x, inner);
        Corner b = cloth_corner(figure, corners.y, inner);
        Corner c = cloth_corner(figure, corners.z, inner);
        float above = dot(face_normal(a.start, b.start, c.start), start - a.start);
        float side = inner ? remembered_side(entry, above) : (above >= 0.0 ? 1.0 : -1.0);
        float gap = spread;
        if (inner) {
            gap = layer_gap(corners, job.rest[i], side, thick);
        } else if (own) {
            float3 rest = job.rest[i].xyz;
            Foot closest = foot_on_triangle(rest, job.rest[corners.x].xyz, job.rest[corners.y].xyz, job.rest[corners.z].xyz);
            gap = min(spread, distance(rest, closest.point));
        }
        sight = sight_on(a.start, b.start, c.start, a.end, b.end, c.end, gap, side, inner ? FOREVER : SUNK, start);
        if (own && !inner) {
            sight.law = FOLD;
        }
    }
    return sight;
}

struct Rise {
    float3 lifted;
    float lifts;
    float climbed;
    float steps[FACES];
};

[ForceInline]
void press(uint at, uint kept, float4 plane, float4 moved, Law law, float step, inout Rise rise) {
    float sunk = moved.w - 1.0;
    float lift = clamp(sunk, 0.0, step);
    job.planes[at + FACE_VECS * kept] = plane;
    job.planes[at + FACE_VECS * kept + 1u] = float4(moved.xyz, moved.w - lift);
    job.planes[at + FACE_VECS * kept + 2u] = float4(law.penalty, law.grip, law.presses ? 1.0 : 0.0, law.share);
    rise.steps[kept] = lift;
    if (sunk > 0.0) {
        rise.lifted += plane.xyz * lift;
        rise.lifts += 1.0;
        rise.climbed += lift;
    }
}

[ForceInline]
float4 face(uint i, Trait trait, float3 start, float before, float alpha, float step) {
    uint base = i * CONTACT_WORDS;
    uint out_at = i * PLANE_VECS;
    bool touching = trait.a.x != 0.0 && trait.b.w >= 0.0;
    float3 inward = -target_normal(i, alpha);
    bool pressed = false;
    uint kept = 0u;
    Rise rise;
    rise.lifted = float3(0.0);
    rise.lifts = 0.0;
    rise.climbed = 0.0;
    float3 exits[SOLID_CANDIDATES];
    for (uint k = 0u; k < SOLID_CANDIDATES; ++k) {
        exits[k] = float3(0.0);
        if (touching) {
            uint at = base + SOLID_WORD + k;
            uint2 words = uint2(job.contacts[at], job.contacts[at + SOLID_CANDIDATES]);
            Solid solid = sight_of_solid(words, job.contacts[at + 2u * SOLID_CANDIDATES], trait.e.y, inward, start, before, alpha);
            job.contacts[at + 2u * SOLID_CANDIDATES] = solid.memory;
            if (solid.moved.w > 0.0) {
                pressed = pressed || solid.law.presses;
                press(out_at, kept, solid.plane, solid.moved, solid.law, step, rise);
                kept += 1u;
            }
            if (solid.inside) {
                exits[k] = solid.exit;
            }
        }
    }
    float4 seen[BODY_CANDIDATES];
    float4 planes[BODY_CANDIDATES];
    float4 moves[BODY_CANDIDATES];
    Law laws[BODY_CANDIDATES];
    uint sides[BODY_CANDIDATES];
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        Sight sight = unseen();
        if (touching && job.contacts[base + k] != NONE) {
            sight = sight_of(i, k, (uint(trait.f.w) & UNDER) == 0u, inward, start, before, alpha);
        }
        seen[k] = float4(sight.normal, sight.reach);
        planes[k] = sight.plane;
        moves[k] = sight.moved;
        laws[k] = sight.law;
        sides[k] = sight.side;
    }
    for (uint k = 0u; k < BODY_CANDIDATES; ++k) {
        bool pressing = sides[k] == FRONT;
        if (sides[k] == BEHIND) {
            pressing = true;
            for (uint other = 0u; other < BODY_CANDIDATES; ++other) {
                if (dot(seen[other].xyz, seen[k].xyz) < OPPOSING && seen[other].w < seen[k].w) {
                    pressing = false;
                }
            }
            for (uint solid = 0u; solid < SOLID_CANDIDATES; ++solid) {
                if (dot(exits[solid], seen[k].xyz) < OPPOSING) {
                    pressing = false;
                }
            }
        }
        if (pressing) {
            pressed = pressed || laws[k].presses;
            press(out_at, kept, planes[k], moves[k], laws[k], step, rise);
            kept += 1u;
        }
    }
    uint flags = job.contacts[base + FLAG_WORD];
    bool tangled = flags != NONE && (flags & TANGLED) != 0u;
    float4 contact = job.piece_vecs[PIECE_VECS * trait.d.x + PIECE_CONTACT];
    uint inner_triangles = asuint(job.piece_vecs[PIECE_VECS * trait.d.x + PIECE_LAYER].x);
    for (uint k = 0u; k < CLOTH_CANDIDATES; ++k) {
        Sight sight = unseen();
        uint entry = job.contacts[base + CLOTH_WORD + k];
        if (trait.a.x != 0.0 && entry != NONE) {
            sight = sight_of_cloth(i, entry, trait.b.z, max(trait.b.z, trait.b.w), contact.y > 0.5 && !tangled, inner_triangles, start);
        }
        if (sight.side != UNSEEN) {
            press(out_at, kept, sight.plane, sight.moved, sight.law, step, rise);
            kept += 1u;
        }
    }
    if (kept < FACES) {
        job.planes[out_at + FACE_VECS * kept + 1u] = float4(0.0);
    }
    if (rise.lifts > 1.5 && length(rise.lifted) < PINCHED * rise.climbed) {
        for (uint k = 0u; k < kept; ++k) {
            float4 moved = job.planes[out_at + FACE_VECS * k + 1u];
            job.planes[out_at + FACE_VECS * k + 1u] = float4(moved.xyz, moved.w + rise.steps[k]);
        }
        rise.lifted = float3(0.0);
    }
    return float4(rise.lifted / max(rise.lifts, 1.0), pressed ? 1.0 : 0.0);
}

[ForceInline]
void prepare(float before, float alpha, float h) {
    for (uint i = first + lane; i < first + count; i += THREADS) {
        Trait trait = job.traits[i];
        float3 from = began(i);
        float3 posed_before = target(i, before);
        uint parent = trait.d.z;
        float3 lean = float3(0.0);
        if (parent != NONE) {
            lean = (from - began(parent)) - (posed_before - target(parent, before));
        }
        job.aims[AIM_VECS * i + AIM_LEAN] = float4(lean, trait.e.x);
        job.aims[AIM_VECS * i + AIM_PLACED] = float4(from - posed_before, 0.0);
        float4 lifted = face(i, trait, from, before, alpha, RISE_SPEED * h);
        job.aims[AIM_VECS * i + AIM_LIFTED] = lifted;
        job.preds[i] = float4(job.preds[i].xyz + lifted.xyz, 0.0);
    }
}

[ForceInline]
void fold() {
    for (uint i = first + lane; i < first + count; i += THREADS) {
        float3 start = began(i);
        float3 folded = float3(0.0);
        uint to = job.offsets[i + 1u].y;
        for (uint at = job.offsets[i].y; at < to; ++at) {
            float4 goal_before = job.goals[GOAL_VECS * at + 1u];
            folded += (start - goal_before.xyz) * goal_before.w;
        }
        job.aims[AIM_VECS * i + AIM_FOLDED] = float4(folded, 0.0);
    }
}

struct Drive {
    float3 force;
    Symmetric hessian;

    [ForceInline]
    [mutating] void spring(float3 offset, float3 offset_before, float stiffness, float mass, float damping_ratio, float h) {
        float damping = 2.0 * damping_ratio * sqrt(stiffness * mass) / h;
        force -= offset * stiffness + (offset - offset_before) * damping;
        hessian.add_scaled_identity(stiffness + damping);
    }

    [ForceInline]
    [mutating] bool wall(float3 normal, float depth, float stiffness) {
        if (depth >= 0.0) {
            return false;
        }
        force -= normal * (stiffness * depth);
        hessian.add_outer(normal, stiffness);
        return true;
    }
};

[ForceInline]
void rub(inout Drive drive, float3 normal, float3 slid, float load, float h) {
    float3 along = slid - normal * dot(slid, normal);
    float grip = max(load, 0.0) / max(length(along), STATIC_SPEED * h);
    drive.force -= along * grip;
    drive.hessian.add_across(normal, grip);
}

[ForceInline]
Drive still() {
    Drive drive;
    drive.force = float3(0.0);
    drive.hessian.diagonal = float3(0.0);
    drive.hessian.off = float3(0.0);
    return drive;
}

[ForceInline]
void share(Drive drive, uint slot) {
    uint at = slot * SHARE_VECS;
    shared_store(__getAddress(shares[at]), float4(drive.force, 0.0));
    shared_store(__getAddress(shares[at + 1u]), float4(drive.hessian.diagonal, 0.0));
    shared_store(__getAddress(shares[at + 2u]), float4(drive.hessian.off, 0.0));
}

[ForceInline]
Drive gathered(uint slot) {
    uint at = slot * SHARE_VECS;
    Drive drive;
    drive.force = shared_load(__getAddress(shares[at])).xyz;
    drive.hessian.diagonal = shared_load(__getAddress(shares[at + 1u])).xyz;
    drive.hessian.off = shared_load(__getAddress(shares[at + 2u])).xyz;
    return drive;
}

[ForceInline]
void stretch(uint i, uint slot, float h) {
    float4 trait_a = job.trait_vecs[TRAIT_VECS * i];
    uint4 trait_d = asuint(job.trait_vecs[TRAIT_VECS * i + 3u]);
    float4 trait_e = job.trait_vecs[TRAIT_VECS * i + 4u];
    float4 trait_f = job.trait_vecs[TRAIT_VECS * i + 5u];
    float viscosity = trait_f.y;
    uint4 here = job.offsets[i];
    uint4 next = job.offsets[i + 1u];
    float3 x = position(i);
    float mass = 1.0 / trait_a.x;
    float inertia = mass / (h * h);
    float held = 1.0 - clamp(job.piece_vecs[PIECE_VECS * trait_d.x + PIECE_GRAB].x, 0.0, 1.0);
    float3 posed = job.aims[AIM_VECS * i].xyz;
    Drive drive = still();
    drive.force = -inertia * (x - job.preds[i].xyz);
    drive.hessian.diagonal = float3(inertia);
    float3 began_at = began(i);
    bool settling = job.figure.w != 0u;
    float eased = EASED_STRAIN * (1.0 - job.piece_vecs[PIECE_VECS * trait_d.x + PIECE_GRAB].y);

    for (uint at = here.x; at < next.x; ++at) {
        Link link = job.links[at];
        float3 d = x - position(link.other());
        float span = length(d);
        if (span > 1.0e-9) {
            float3 n = d / span;
            float stretched = span - link.rest();
            float stiffness = 1.0 / link.compliance();
            float compression = min(trait_f.z * link.reduced_mass(), stiffness);
            if (!settling) {
                float strained = distance(began_at, began(link.other())) - link.rest();
                bool taut = stretched > 0.0;
                float parted = stretched - (taut ? max(strained, 0.0) : min(strained, 0.0));
                float resisted = LINK_DAMPING * link.reduced_mass() / (h * h);
                if (!taut) {
                    float rubbed = INNER_FRICTION * link.reduced_mass() / max(abs(parted), 1.0e-9);
                    resisted = min(resisted, rubbed) + 2.0 * sqrt(compression * link.reduced_mass()) / h;
                }
                drive.force -= n * (resisted * parted);
                drive.hessian.add_outer(n, resisted);
            }
            if (stretched > 0.0) {
                if (eased > 0.0) {
                    float give = EASED_STIFFNESS * link.reduced_mass();
                    drive.force -= n * (give * stretched);
                    drive.hessian.add_outer(n, give);
                    stretched = max(stretched - eased * link.rest(), 0.0);
                    stiffness = stretched > 0.0 ? stiffness : 0.0;
                }
                float pull = stiffness * stretched;
                drive.force -= n * pull;
                drive.hessian.add_outer(n, stiffness);
                drive.hessian.add_across(n, pull / span);
                float over = stretched - TAUT_STRAIN * link.rest();
                if (over > 0.0 && !link.yields()) {
                    float taut = TAUT_PENALTY * link.reduced_mass() / (h * h);
                    drive.force -= n * (taut * over);
                    drive.hessian.add_outer(n, taut);
                    drive.hessian.add_across(n, taut * over / span);
                }
            } else {
                drive.force -= n * (compression * stretched);
                drive.hessian.add_outer(n, compression);
            }
        }
    }

    uint parent = trait_d.z;
    if (parent != NONE && trait_e.x > 0.0 && held > 0.0) {
        float4 parent_aim = job.aims[AIM_VECS * parent];
        float reduced = 1.0 / (trait_a.x + parent_aim.w);
        float3 offset = (x - position(parent)) - (posed - parent_aim.xyz);
        float3 offset_before = job.aims[AIM_VECS * i + AIM_LEAN].xyz;
        drive.spring(offset, offset_before, trait_e.x * reduced * held, reduced, viscosity, h);
    }
    for (uint at = here.z; at < next.z; ++at) {
        uint child = job.child_items[at];
        float4 child_aim = job.aims[AIM_VECS * child];
        float4 child_lean = job.aims[AIM_VECS * child + AIM_LEAN];
        float restore = child_lean.w * held;
        if (restore > 0.0) {
            float reduced = 1.0 / (trait_a.x + child_aim.w);
            float3 offset = (x - position(child)) - (posed - child_aim.xyz);
            drive.spring(offset, -child_lean.xyz, restore * reduced, reduced, viscosity, h);
        }
    }
    share(drive, slot);
}

[ForceInline]
void hold(uint i, uint slot, float alpha, float h) {
    float4 trait_a = job.trait_vecs[TRAIT_VECS * i];
    float4 trait_b = job.trait_vecs[TRAIT_VECS * i + 1u];
    uint piece = asuint(job.trait_vecs[TRAIT_VECS * i + 3u].x);
    float4 trait_f = job.trait_vecs[TRAIT_VECS * i + 5u];
    float3 x = position(i);
    float3 start = began(i);
    float3 posed = job.aims[AIM_VECS * i].xyz;
    float mass = 1.0 / trait_a.x;
    float inertia = mass / (h * h);
    float hard = HARD_PENALTY * inertia;
    float limit = LIMIT_PENALTY * inertia;
    float taut = TETHER_PENALTY * inertia;
    float friction = trait_f.x;
    float viscosity = trait_f.y;
    float held = 1.0 - clamp(job.piece_vecs[PIECE_VECS * piece + PIECE_GRAB].x, 0.0, 1.0);
    uint4 here = job.offsets[i];
    uint4 next = job.offsets[i + 1u];
    Drive drive = still();
    drive.force = job.aims[AIM_VECS * i + AIM_FOLDED].xyz;

    for (uint at = here.y; at < next.y; ++at) {
        float4 goal = job.goals[GOAL_VECS * at];
        drive.force -= (x - goal.xyz) * goal.w;
        drive.hessian.add_scaled_identity(goal.w);
    }
    float3 placed_before = job.aims[AIM_VECS * i + AIM_PLACED].xyz;
    if (trait_a.z > 0.0 && held > 0.0) {
        drive.spring(x - posed, placed_before, trait_a.z * mass * held, mass, viscosity, h);
    }
    float4 form = job.piece_vecs[PIECE_VECS * piece + PIECE_SUPPORT];
    float3 propped = support(i) * (form.x * mass * held);
    float prop = length(propped);
    if (prop > 0.0) {
        drive.force += propped;
        drive.spring(x - posed, placed_before, prop / form.y, mass, viscosity, h);
    }

    float seam = fastened(i);
    if (seam > 0.0) {
        float3 left = placed_before * max(1.0 - SEAM_PACE * h / max(length(placed_before), 1.0e-9), 0.0);
        float stiffness = SEAM_STIFFNESS * seam / (1.0 - min(seam, 0.99)) * mass;
        drive.spring(x - posed - left, placed_before - left, stiffness, mass, 1.0, h);
    }

    for (uint at = here.w; at < next.w; ++at) {
        Tether tether = job.tethers[at];
        float4 anchor = job.aims[AIM_VECS * tether.anchor];
        float3 d = x - anchor.xyz;
        float span = length(d);
        if (anchor.w == 0.0 && span > tether.longest && span > 1.0e-9) {
            float3 n = d / span;
            float over = span - tether.longest;
            drive.force -= n * (taut * over);
            drive.hessian.add_outer(n, taut);
            drive.hessian.add_across(n, taut * over / span);
        }
    }
    bool pressed = job.aims[AIM_VECS * i + AIM_LIFTED].w > 0.5;
    if (trait_a.w >= 0.0 && held > 0.0 && !pressed) {
        float3 d = x - posed;
        float span = length(d);
        float reach = trait_a.w / held;
        if (span > reach && span > 1.0e-9) {
            float3 n = d / span;
            float over = span - reach;
            drive.force -= n * (limit * over);
            drive.hessian.add_outer(n, limit);
            drive.hessian.add_across(n, limit * over / span);
        }
    }
    if (trait_b.y >= 0.0 && held > 0.0 && !pressed) {
        float3 normal = target_normal(i, alpha);
        drive.wall(normal, dot(normal, x - posed) + trait_b.y, BACKSTOP_PENALTY * inertia);
    }
    if (job.flags.x != 0u) {
        float3 up = float3(0.0, 1.0, 0.0);
        float depth = x.y - job.step.z - trait_b.w;
        if (drive.wall(up, depth, hard)) {
            rub(drive, up, x - start, friction * -hard * depth, h);
        }
    }

    uint planes_at = i * PLANE_VECS;
    float3 resisting = float3(0.0);
    bool more = true;
    for (uint k = 0u; k < FACES && more; ++k) {
        float4 moved = job.planes[planes_at + FACE_VECS * k + 1u];
        float4 law = job.planes[planes_at + FACE_VECS * k + 2u];
        more = moved.w > 0.0;
        if (more && law.z < 0.5) {
            float4 plane = job.planes[planes_at + FACE_VECS * k];
            float depth = (dot(plane.xyz, x) - plane.w + moved.w - 1.0) * law.w;
            float firm = law.x * inertia;
            if (drive.wall(plane.xyz, depth, firm)) {
                resisting -= plane.xyz * depth;
            }
            if (depth < 0.0) {
                rub(drive, plane.xyz, (x - start) - moved.xyz, friction * law.y * -firm * depth, h);
            }
        }
    }
    more = pressed;
    for (uint k = 0u; k < FACES && more; ++k) {
        float4 moved = job.planes[planes_at + FACE_VECS * k + 1u];
        float4 law = job.planes[planes_at + FACE_VECS * k + 2u];
        more = moved.w > 0.0;
        if (more && law.z > 0.5) {
            float4 plane = job.planes[planes_at + FACE_VECS * k];
            float depth = dot(plane.xyz, x) - plane.w + moved.w - 1.0;
            float against = dot(resisting, resisting);
            float3 pushed = plane.xyz;
            if (against > 0.0 && dot(resisting, plane.xyz) < 0.0) {
                pushed = -resisting * rsqrt(against);
            }
            drive.wall(pushed, depth, law.x * inertia);
        }
    }
    share(drive, slot);
}

[ForceInline]
void sweep(float alpha, float h) {
    for (uint colour = 0u; colour < job.colours.y; ++colour) {
        uint from = plan(2u * colour);
        uint size = plan(2u * colour + 1u) - from;
        for (uint item = lane; item < 2u * size; item += THREADS) {
            uint i = from + item / 2u;
            if (item % 2u == 0u) {
                stretch(i, item, h);
            } else {
                hold(i, item, alpha, h);
            }
        }
        group_barrier();
        for (uint k = lane; k < size; k += THREADS) {
            if (sewn(from + k)) {
                continue;
            }
            Drive pulled = gathered(2u * k);
            Drive held = gathered(2u * k + 1u);
            pulled.force += held.force;
            pulled.hessian.diagonal += held.hessian.diagonal;
            pulled.hessian.off += held.hessian.off;
            place(from + k, position(from + k) + pulled.hessian.solve(pulled.force));
        }
        Positions.exchange();
    }
}

[ForceInline]
float3 swung(float3 from, float3 to, float3 v) {
    float along = dot(from, to);
    return along > -0.999 ? v - (from + to) * (dot(from + to, v) / (1.0 + along)) + to * (2.0 * dot(from, v)) : v;
}

[ForceInline]
float3 heading(float3 from, float3 to, float3 otherwise) {
    float3 along = to - from;
    float span = dot(along, along);
    return span > 1.0e-16 ? along * rsqrt(span) : otherwise;
}

[ForceInline]
void follow() {
    float settled = job.figure.w != 0u ? 1.0 : 1.0 - exp(-job.step.w / FOLLOW_TIME);
    for (uint at = lane; at < job.bends_range.w; at += THREADS) {
        uint4 follower = job.followers[job.bends_range.z + at];
        float3 origin = position(follower.y);
        float3 offset_posed = target(follower.x, 1.0) - target(follower.y, 1.0);
        float3 heading_posed = heading(target(follower.z, 1.0), target(follower.w, 1.0), float3(0.0));
        float3 heading_now = heading(position(follower.z), position(follower.w), float3(0.0));
        float3 placed = origin + offset_posed;
        if (any(heading_posed != float3(0.0)) && any(heading_now != float3(0.0))) {
            float along = dot(offset_posed, heading_posed);
            float3 across_posed = offset_posed - heading_posed * along;
            float width = length(across_posed);
            float3 wanted = swung(heading_posed, heading_now, across_posed);
            float3 heading_then = heading(job.step_start[follower.z].xyz, job.step_start[follower.w].xyz, heading_now);
            float3 offset_then = job.step_start[follower.x].xyz - job.step_start[follower.y].xyz;
            float3 kept = swung(heading_then, heading_now, offset_then - heading_then * dot(offset_then, heading_then));
            kept -= heading_now * dot(kept, heading_now);
            float kept_squared = dot(kept, kept);
            float trust = settled * smoothstep(-0.9, -0.5, dot(heading_posed, heading_now));
            float3 across = wanted;
            if (kept_squared > 1.0e-16 && width > 1.0e-8) {
                float3 blended = lerp(kept * rsqrt(kept_squared), wanted / width, trust);
                float blended_squared = dot(blended, blended);
                across = blended_squared > 1.0e-12 ? blended * (width * rsqrt(blended_squared)) : wanted;
            }
            placed = origin + heading_now * along + across;
        }
        place(follower.x, placed);
    }
}

[ForceInline]
void grip(float alpha, float h) {
    float substeps = float(job.steps.x);
    for (uint at = lane; at < job.flags.y; at += THREADS) {
        uint4 entry = job.grabbed[at];
        uint i = entry.x;
        if (!mine(i)) {
            continue;
        }
        float4 from = job.grabs_from[entry.z];
        float4 to = job.grabs_to[entry.z];
        float strength = clamp(lerp(from.w, to.w, alpha) * asfloat(entry.w), 0.0, 1.0);
        if (!(strength > 0.0)) {
            continue;
        }
        float share = strength >= 1.0 ? 1.0 : 1.0 - pow(1.0 - strength, 1.0 / substeps);
        float3 grabbed = lerp(from.xyz, to.xyz, alpha) + target(i, alpha) - target(entry.y, alpha);
        float3 x = position(i);
        place(i, x + clamp_length((grabbed - x) * share, GRIP_PACE * h));
    }
}

[ForceInline]
void finish(float alpha, float h) {
    float rate = 1.0 / h;
    for (uint i = first + lane; i < first + count; i += THREADS) {
        float3 x = position(i);
        float3 moved = x - job.starts[i].xyz;
        float3 lifted = job.aims[AIM_VECS * i + AIM_LIFTED].xyz;
        float rise = length(lifted);
        if (rise > 0.0) {
            moved -= lifted * (clamp(dot(moved, lifted) / rise, 0.0, rise) / rise);
        }
        float3 v = moved * rate;
        float inverse_mass = job.trait_vecs[TRAIT_VECS * i].x;
        float yielded = 0.0;
        if (inverse_mass != 0.0) {
            float3 pulled = job.aims[AIM_VECS * i + AIM_PULLED].xyz;
            float pull_squared = dot(pulled, pulled);
            if (pull_squared > 0.0) {
                yielded = clamp(1.0 + dot(x - job.preds[i].xyz, pulled) / pull_squared, 0.0, 1.0);
            }
            uint piece = asuint(job.trait_vecs[TRAIT_VECS * i + 3u].x);
            float fastest_allowed = job.piece_vecs[PIECE_VECS * piece + PIECE_RESPONSE].x;
            float speed = length(v);
            if (speed > fastest_allowed) {
                v *= fastest_allowed / speed;
            }
        }
        bool astray = job.velocities[i].w < 0.0 && distance(x, target(i, alpha)) > SEWN_REACH;
        bool adrift = is_seam(i) && (fastened(i) < 1.0 || astray);
        job.velocities[i] = float4(v, adrift ? ADRIFT : yielded);
    }
}

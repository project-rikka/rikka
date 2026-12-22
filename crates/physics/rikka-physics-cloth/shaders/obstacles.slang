import cloth.common;
import cloth.world;
import cloth.grid;

struct Push {
    Figures figures;
    Uints cells;
    Uints items;
    Vec4s spheres;
    Uints large;
    uint listed;
    uint placing;
    float step_span;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

[shader("compute")]
[numthreads(128, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint at = thread.x;
    uint figure = 0u;
    for (; figure < pc.listed; ++figure) {
        uint4 counts = pc.figures[figure].counts;
        uint obstacles = counts.w + counts.y;
        if (at < obstacles) {
            break;
        }
        at -= obstacles;
    }
    if (figure == pc.listed) {
        return;
    }
    Figure f = pc.figures[figure];
    uint body_triangles = f.counts.w;
    uint id = figure << FIGURE_SHIFT;
    GridWriter grid = { pc.cells, pc.items, pc.spheres, pc.large, pc.placing, false };
    if (at < body_triangles) {
        uint4 corners = f.body_triangles[at];
        float3 a0 = f.body_from[corners.x].xyz;
        float3 b0 = f.body_from[corners.y].xyz;
        float3 c0 = f.body_from[corners.z].xyz;
        float3 a1 = f.body_to[corners.x].xyz;
        float3 b1 = f.body_to[corners.y].xyz;
        float3 c1 = f.body_to[corners.z].xyz;
        float3 low0 = min(min(a0, b0), c0);
        float3 high0 = max(max(a0, b0), c0);
        float3 low1 = min(min(a1, b1), c1);
        float3 high1 = max(max(a1, b1), c1);
        grid.insert(id | at, min(low0, low1), max(high0, high1));
        return;
    }
    uint t = at - body_triangles;
    uint4 corners = f.triangles[t];
    if (f.pieces[PIECE_VECS * corners.w + PIECE_CONTACT].x < 0.5) {
        return;
    }
    float3 a0 = f.step_start[corners.x].xyz;
    float3 b0 = f.step_start[corners.y].xyz;
    float3 c0 = f.step_start[corners.z].xyz;
    float3 a1 = a0 + clamp_length(f.step_motion[corners.x].xyz * pc.step_span, MAX_SWEEP_STEP);
    float3 b1 = b0 + clamp_length(f.step_motion[corners.y].xyz * pc.step_span, MAX_SWEEP_STEP);
    float3 c1 = c0 + clamp_length(f.step_motion[corners.z].xyz * pc.step_span, MAX_SWEEP_STEP);
    float3 low = min(min(min(a0, b0), c0), min(min(a1, b1), c1));
    float3 high = max(max(max(a0, b0), c0), max(max(a1, b1), c1));
    float2 relief = corner_relief(f.rest, corners);
    float above = relief.x;
    float below = relief.y;
    if (above > 0.0 || below > 0.0) {
        float3 n0 = face_normal(a0, b0, c0);
        float3 n1 = face_normal(a1, b1, c1);
        low += min(min(min(n0 * above, n1 * above), min(-n0 * below, -n1 * below)), float3(0.0));
        high += max(max(max(n0 * above, n1 * above), max(-n0 * below, -n1 * below)), float3(0.0));
    }
    grid.insert(id | CLOTH | t, low, high);
}

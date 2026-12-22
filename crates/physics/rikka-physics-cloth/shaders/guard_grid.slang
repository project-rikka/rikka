import cloth.guard;

struct Push {
    Surfaces surfaces;
    ReadVec4s now;
    ReadVec4s goal;
    Uvec4s faces;
    Uints cells;
    Uints items;
    Vec4s spheres;
    Uints large;
    uint listed;
    uint placing;
};

[[vk::push_constant]] ConstantBuffer<Push> pc;

[shader("compute")]
[numthreads(128, 1, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    uint at = thread.x;
    for (uint figure = 0u; figure < pc.listed; ++figure) {
        Surface surface = pc.surfaces[figure];
        if (at >= surface.obstacles()) {
            at -= surface.obstacles();
            continue;
        }
        uint sides = surface.borders[at];
        if (sides == NOT_A_SURFACE) {
            return;
        }
        uint3 corners = surface.corners(at);
        if (pc.placing == 0u) {
            uint closed = surface.closed(at) ? FACE_CLOSED : 0u;
            pc.faces[thread.x] = uint4(corners, sides | closed | (figure << FACE_FIGURE));
        }
        Swept swept = swept_triangle(pc.now, pc.goal, corners);
        GridWriter grid = { pc.cells, pc.items, pc.spheres, pc.large, pc.placing, true };
        grid.insert(thread.x | (at < surface.counts.y ? CLOTH : 0u), swept.low, swept.high);
        return;
    }
}

import cloth.common;
import cloth.world;

static const uint HALF_LEVEL = LEVEL_CELLS / 2u;
static const uint COARSER = 1u;

uint parted_hash(int3 cell, uint level, bool cloth) {
    uint h = grid_hash(cell, level) - level * LEVEL_CELLS;
    return (h & (HALF_LEVEL - 1u)) + (cloth ? HALF_LEVEL : 0u) + (level - COARSER) * LEVEL_CELLS;
}

struct GridWriter {
    Uints cells;
    Uints items;
    Vec4s spheres;
    Uints large;
    uint placing;
    bool parted;

    void insert(uint id, float3 low, float3 high) {
        float radius = 0.5 * length(high - low);
        float4 sphere = float4(0.5 * (low + high), (id & CLOTH) != 0u ? -radius : radius);
        uint level = LEVELS;
        for (uint candidate = parted ? COARSER : 0u; candidate < LEVELS && level == LEVELS; ++candidate) {
            if (all(grid_cell(high, candidate) - grid_cell(low, candidate) <= int3(1))) {
                level = candidate;
            }
        }
        if (level == LEVELS) {
            if (placing == 0u) {
                uint slot = queue_atomic_add(large.at(0), 1u);
                if (slot < LARGE_OBSTACLES) {
                    large[1u + slot] = id;
                }
            }
            return;
        }
        int3 from = grid_cell(low, level);
        int3 to = grid_cell(high, level);
        for (int z = from.z; z <= to.z; ++z) {
            for (int y = from.y; y <= to.y; ++y) {
                for (int x = from.x; x <= to.x; ++x) {
                    int3 at = int3(x, y, z);
                    uint cell = parted ? parted_hash(at, level, (id & CLOTH) != 0u) : grid_hash(at, level);
                    if (placing == 0u) {
                        queue_atomic_add(cells.at(cell), 1u);
                    } else {
                        uint slot = queue_atomic_add(cells.at(GRID_CELLS + 1u + cell), 1u);
                        items[slot] = id;
                        spheres[slot] = sphere;
                    }
                }
            }
        }
    }
};

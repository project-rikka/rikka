import cloth.common;
import cloth.world;

struct Trait : INonWritable {
    float4 a;
    float4 b;
    float4 c;
    uint4 d;
    float4 e;
    float4 f;

    static Trait load_from<let ALIGN : int>(Trait* address) {
        return {
            load_non_writable<16>(__getAddress(address->a)),
            load_non_writable<16>(__getAddress(address->b)),
            load_non_writable<16>(__getAddress(address->c)),
            load_non_writable<16>(__getAddress(address->d)),
            load_non_writable<16>(__getAddress(address->e)),
            load_non_writable<16>(__getAddress(address->f)),
        };
    }
};

typealias Traits = NonWritableBuffer<Trait, 16>;

static const uint LINK_YIELDS = 0x80000000u;

struct Link : INonWritable {
    uint4 ids;

    static Link load_from<let ALIGN : int>(Link* address) {
        return { load_non_writable<16>(__getAddress(address->ids)) };
    }

    uint other() {
        return ids.x & ~LINK_YIELDS;
    }

    bool yields() {
        return (ids.x & LINK_YIELDS) != 0u;
    }

    float rest() {
        return asfloat(ids.y);
    }

    float reduced_mass() {
        return asfloat(ids.z);
    }

    float compliance() {
        return asfloat(ids.w);
    }
};

typealias Links = NonWritableBuffer<Link, 16>;

struct Bend : INonWritable {
    uint4 ids;
    uint4 slots;
    float4 rest[4];
    float4 damping;

    static Bend load_from<let ALIGN : int>(Bend* address) {
        Bend bend;
        bend.ids = load_non_writable<16>(__getAddress(address->ids));
        bend.slots = load_non_writable<16>(__getAddress(address->slots));
        bend.rest[0] = load_non_writable<16>(__getAddress(address->rest[0]));
        bend.rest[1] = load_non_writable<16>(__getAddress(address->rest[1]));
        bend.rest[2] = load_non_writable<16>(__getAddress(address->rest[2]));
        bend.rest[3] = load_non_writable<16>(__getAddress(address->rest[3]));
        bend.damping = load_non_writable<16>(__getAddress(address->damping));
        return bend;
    }
};

typealias Bends = NonWritableBuffer<Bend, 16>;

struct Tether : INonWritable {
    uint anchor;
    float longest;
    uint2 padding;

    static Tether load_from<let ALIGN : int>(Tether* address) {
        return {
            load_non_writable<16>(__getAddress(address->anchor)),
            load_non_writable<4>(__getAddress(address->longest)),
            load_non_writable<8>(__getAddress(address->padding)),
        };
    }
};

typealias Tethers = NonWritableBuffer<Tether, 16>;

struct Piece : INonWritable {
    float4 centre;
    float4 felt;
    float4 turn;
    float4 carried;
    float4 spin;
    float4 response;
    float4 flutter;
    float4 contact;
    float4 support;
    uint4 layer_triangles;
    float4 grab;

    static Piece load_from<let ALIGN : int>(Piece* address) {
        return {
            load_non_writable<16>(__getAddress(address->centre)),
            load_non_writable<16>(__getAddress(address->felt)),
            load_non_writable<16>(__getAddress(address->turn)),
            load_non_writable<16>(__getAddress(address->carried)),
            load_non_writable<16>(__getAddress(address->spin)),
            load_non_writable<16>(__getAddress(address->response)),
            load_non_writable<16>(__getAddress(address->flutter)),
            load_non_writable<16>(__getAddress(address->contact)),
            load_non_writable<16>(__getAddress(address->support)),
            load_non_writable<16>(__getAddress(address->layer_triangles)),
            load_non_writable<16>(__getAddress(address->grab)),
        };
    }
};

typealias Pieces = NonWritableBuffer<Piece, 16>;

struct Job : INonWritable {
    Exchanged4s positions;
    Exchanged4s velocities;
    Exchanged4s turns;
    Exchanged4s starts;
    Exchanged4s preds;
    Exchanged4s planes;
    Exchanged4s goals;
    Exchanged4s aims;
    ReadVec4s step_start;
    ReadUvec4s targets_from;
    ReadUvec4s targets_to;
    ReadVec4s rest;
    Traits traits;
    ReadVec4s trait_vecs;
    ReadUvec4s offsets;
    Links links;
    Bends bends;
    ReadUints child_items;
    Tethers tethers;
    ReadUints plan;
    ReadUvec4s triangles;
    ReadUints incident_starts;
    ReadUints incident;
    ReadVec4s normals;
    Pieces pieces;
    ReadVec4s piece_vecs;
    ReadUints padding;
    Vec4s geometry;
    ExchangedUints contacts;
    Figures figures;
    ReadVec4s body_from;
    ReadVec4s body_to;
    ReadUvec4s body_triangles;
    ReadVec4s body_rest;
    Colliders colliders_from;
    Colliders colliders_to;
    ReadVec4s planes_from;
    ReadVec4s planes_to;
    ReadUints cells;
    ReadUints items;
    ReadVec4s spheres;
    ReadUints large;
    Uints nearest;
    ReadVec4s step_motion;
    ReadUvec4s grabbed;
    ReadVec4s grabs_from;
    ReadVec4s grabs_to;
    ReadUvec4s followers;
    uint4 range;
    uint4 colours;
    uint4 bends_range;
    uint4 figure;
    uint4 steps;
    uint4 flags;
    float4 step;
    float4 gravity;
    float4 wind;

    static Job load_from<let ALIGN : int>(Job* address) {
        return {
            load_non_writable<8>(__getAddress(address->positions)),
            load_non_writable<8>(__getAddress(address->velocities)),
            load_non_writable<8>(__getAddress(address->turns)),
            load_non_writable<8>(__getAddress(address->starts)),
            load_non_writable<8>(__getAddress(address->preds)),
            load_non_writable<8>(__getAddress(address->planes)),
            load_non_writable<8>(__getAddress(address->goals)),
            load_non_writable<8>(__getAddress(address->aims)),
            load_non_writable<8>(__getAddress(address->step_start)),
            load_non_writable<8>(__getAddress(address->targets_from)),
            load_non_writable<8>(__getAddress(address->targets_to)),
            load_non_writable<8>(__getAddress(address->rest)),
            load_non_writable<8>(__getAddress(address->traits)),
            load_non_writable<8>(__getAddress(address->trait_vecs)),
            load_non_writable<8>(__getAddress(address->offsets)),
            load_non_writable<8>(__getAddress(address->links)),
            load_non_writable<8>(__getAddress(address->bends)),
            load_non_writable<8>(__getAddress(address->child_items)),
            load_non_writable<8>(__getAddress(address->tethers)),
            load_non_writable<8>(__getAddress(address->plan)),
            load_non_writable<8>(__getAddress(address->triangles)),
            load_non_writable<8>(__getAddress(address->incident_starts)),
            load_non_writable<8>(__getAddress(address->incident)),
            load_non_writable<8>(__getAddress(address->normals)),
            load_non_writable<8>(__getAddress(address->pieces)),
            load_non_writable<8>(__getAddress(address->piece_vecs)),
            load_non_writable<8>(__getAddress(address->padding)),
            load_non_writable<8>(__getAddress(address->geometry)),
            load_non_writable<8>(__getAddress(address->contacts)),
            load_non_writable<8>(__getAddress(address->figures)),
            load_non_writable<8>(__getAddress(address->body_from)),
            load_non_writable<8>(__getAddress(address->body_to)),
            load_non_writable<8>(__getAddress(address->body_triangles)),
            load_non_writable<8>(__getAddress(address->body_rest)),
            load_non_writable<8>(__getAddress(address->colliders_from)),
            load_non_writable<8>(__getAddress(address->colliders_to)),
            load_non_writable<8>(__getAddress(address->planes_from)),
            load_non_writable<8>(__getAddress(address->planes_to)),
            load_non_writable<8>(__getAddress(address->cells)),
            load_non_writable<8>(__getAddress(address->items)),
            load_non_writable<8>(__getAddress(address->spheres)),
            load_non_writable<8>(__getAddress(address->large)),
            load_non_writable<8>(__getAddress(address->nearest)),
            load_non_writable<8>(__getAddress(address->step_motion)),
            load_non_writable<8>(__getAddress(address->grabbed)),
            load_non_writable<8>(__getAddress(address->grabs_from)),
            load_non_writable<8>(__getAddress(address->grabs_to)),
            load_non_writable<8>(__getAddress(address->followers)),
            load_non_writable<16>(__getAddress(address->range)),
            load_non_writable<16>(__getAddress(address->colours)),
            load_non_writable<16>(__getAddress(address->bends_range)),
            load_non_writable<16>(__getAddress(address->figure)),
            load_non_writable<16>(__getAddress(address->steps)),
            load_non_writable<16>(__getAddress(address->flags)),
            load_non_writable<16>(__getAddress(address->step)),
            load_non_writable<16>(__getAddress(address->gravity)),
            load_non_writable<16>(__getAddress(address->wind)),
        };
    }
};

typealias Jobs = NonWritableBuffer<Job, 16>;

void body_endpoints(Figures figures, uint figure, uint triangle, out float3 a0, out float3 b0, out float3 c0, out float3 a1, out float3 b1, out float3 c1) {
    Figure body = figures[figure];
    uint4 corners = body.body_triangles[triangle];
    a0 = body.body_from[corners.x].xyz;
    b0 = body.body_from[corners.y].xyz;
    c0 = body.body_from[corners.z].xyz;
    a1 = body.body_to[corners.x].xyz;
    b1 = body.body_to[corners.y].xyz;
    c1 = body.body_to[corners.z].xyz;
}

__exported import rikka.stage;
import rikka.npr.screen;

struct RikkaUnlitSurface : ISurface<RikkaNoData> {
    [Color] [Srgb] [Default(1.0, 1.0, 1.0, 1.0)] [Group("base")] [Role("albedo")] float4 base_color;
    [Texture("colour")] [Group("base")] [Role("albedo_texture")] RikkaTexture base_texture;
    [Options("off|srgb|linear")] [Default(0)] [Group("base")] [Label("Vertex color")] uint vertex_color;
    [Default(0.0, 0.0)] [Group("uv")] float2 uv_offset;
    [Default(1.0, 1.0)] [Group("uv")] float2 uv_scale;
    [Default(0.0)] [Group("uv")] [Hint("angle")] float uv_rotation;

    [constref]
    float4 painted(float2 uv) {
        return base_color * base_texture.sampled(rikka_uv_transform(uv, uv_offset, uv_scale, uv_rotation));
    }

    [constref]
    RikkaSurfaceData<RikkaNoData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaNoData data;
        data.unused = 0u;
        RikkaSurfaceData<RikkaNoData> s = rikka_surface_data(pixel, data);
        float4 color = painted(pixel.uv) * rikka_vertex_color(pixel.color, vertex_color);
        s.albedo = color.rgb;
        s.alpha = color.a * rikka_npr_skin_reject(context, color.rgb, 1.0);
        return s;
    }

    [constref]
    override float coverage(RikkaCoverage coverage, RikkaContext context) {
        return painted(coverage.uv).a;
    }
};

struct RikkaShadelessModel : IShadingModel {
    typealias Data = RikkaNoData;
    typealias State = RikkaUnlitState;

    RikkaSeeThroughTraits see_through;

    [constref]
    State prepare(RikkaPixel pixel, RikkaSurfaceData<Data> surface, RikkaContext context) {
        State s;
        s.color = surface.albedo;
        s.alpha = surface.alpha;
        return s;
    }

    [constref]
    void direct(inout State state, RikkaLightSample light, inout RikkaShadowQuery shadow, RikkaContext context) {
    }

    [constref]
    void indirect(inout State state, RikkaIndirect indirect, RikkaContext context) {
    }

    [constref]
    float4 resolve(State state, RikkaPixel pixel, RikkaContext context) {
        return float4(state.color, rikka_coverage(context, state.alpha));
    }

    [constref]
    override float4 shade(RikkaPixel pixel, RikkaSurfaceData<Data> surface, RikkaContext context) {
        return resolve(prepare(pixel, surface, context), pixel, context);
    }

    [constref]
    override RikkaSeeThrough seen_through(RikkaContext context) {
        return see_through.seen();
    }
};

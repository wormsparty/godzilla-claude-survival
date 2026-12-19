// Écrit (ton, profondeur, normale compressée) au lieu d'une couleur. Voir render/mod.rs.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, lights, clustered_lights},
    mesh_view_types::{
        DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE,
    },
    mesh_functions::{get_world_from_local, get_local_from_world},
    clustered_forward as clustering,
    shadows,
};

struct InkParams {
    bands: vec3<f32>,
    hatch_width: f32,
    hatch_direction: vec2<f32>,
    hatch_tile_pixels: f32,
    ambient: f32,
    sky_ambient: f32,
    brightness: f32,
    glow: f32,
    hatch_from_uv: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ink: InkParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var hatch_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var hatch_sampler: sampler;

// Chute douce et bornée : plus lisible en aplats qu'une décroissance physique.
fn reach(to_light: vec3<f32>, inverse_square_range: f32) -> f32 {
    let x = saturate(1.0 - dot(to_light, to_light) * inverse_square_range);
    return x * x;
}

fn lighting(position: vec4<f32>, normal: vec3<f32>, frag_coord: vec2<f32>, own: vec2<f32>) -> f32 {
    let view_z = (view.view_from_world * position).z;
    var total = ink.ambient + ink.sky_ambient * (normal.y * 0.5 + 0.5);

    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let light = &lights.directional_lights[i];
        let facing = saturate(dot(normal, (*light).direction_to_light));
        if facing <= 0.0 { continue; }
        var shadow = 1.0;
        if ((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            shadow = shadows::fetch_directional_shadow(i, position, normal, view_z, frag_coord);
        }
        total += (*light).color.r * facing * shadow;
    }

    let cluster = clustering::view_fragment_cluster_index(frag_coord, view_z, false);
    let ranges = clustering::unpack_clusterable_object_index_ranges(cluster);
    for (var i = ranges.first_point_light_index_offset; i < ranges.first_rect_light_index_offset; i++) {
        let id = clustering::get_clusterable_object_id(i);
        let light = &clustered_lights.data[id];
        let to_light = (*light).position_radius.xyz - position.xyz;
        let direction = normalize(to_light);
        var amount = (*light).color_inverse_square_range.r
            * reach(to_light, (*light).color_inverse_square_range.w)
            * saturate(dot(normal, direction));
        if amount <= 0.001 { continue; }
        let casts = ((*light).flags & POINT_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u;
        if i >= ranges.first_spot_light_index_offset {
            let custom_data = (*light).light_custom_data;
            var axis = vec3(custom_data.x, 0.0, custom_data.y);
            axis.y = sqrt(max(0.0, 1.0 - dot(axis, axis)));
            if ((*light).flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u { axis.y = -axis.y; }
            amount *= saturate(dot(-axis, direction) * custom_data.z + custom_data.w);
            if casts {
                amount *= shadows::fetch_spot_shadow(
                    id, position, normal, (*light).shadow_map_near_z, frag_coord);
            }
        } else if casts {
            amount *= shadows::fetch_point_shadow(id, position, normal, frag_coord);
        }
        total += amount;
    }
    return total * own.x + own.y;
}

// Coordonnées 0 à 3 : partie entière = ton, partie fractionnaire = position dans la bande.
fn to_bands(light: f32) -> f32 {
    let b = ink.bands;
    if light < b.x { return light / b.x; }
    if light < b.y { return 1.0 + (light - b.x) / (b.y - b.x); }
    if light < b.z { return 2.0 + (light - b.y) / (b.z - b.y); }
    return 3.0 + min((light - b.z) / b.z, 0.99);
}

// Deux échelles voisines du motif, choisies pour que les traits gardent une taille à peu près
// constante à l'écran tout en restant collés à la surface.
fn hatch_threshold(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> f32 {
    let d = ink.hatch_direction;
    let turn = mat2x2(d.x, -d.y, d.y, d.x);
    let pixel = sqrt(max(length(dx) * length(dy), 1e-12));
    let octave = log2(1.0 / (pixel * ink.hatch_tile_pixels));
    let scale = exp2(floor(octave));
    let p = turn * uv * scale;
    let px = turn * dx * scale;
    let py = turn * dy * scale;
    let coarse = textureSampleGrad(hatch_texture, hatch_sampler, p, px, py).r;
    let fine = textureSampleGrad(hatch_texture, hatch_sampler, p * 2.0, px * 2.0, py * 2.0).r;
    return mix(coarse, fine, smoothstep(0.35, 0.65, fract(octave)));
}

fn surface_hatch(in: VertexOutput, local_normal: vec3<f32>, local: vec3<f32>) -> f32 {
    let dx = dpdx(local);
    let dy = dpdy(local);
@if(VERTEX_UVS_A) {
    let uv_dx = dpdx(in.uv);
    let uv_dy = dpdy(in.uv);
    if ink.hatch_from_uv > 0.5 { return hatch_threshold(in.uv, uv_dx, uv_dy); }
}
    // Un seul axe dominant : mélanger trois projections brouillerait les traits.
    let n = abs(local_normal);
    if n.y >= n.x && n.y >= n.z { return hatch_threshold(local.xz, dx.xz, dy.xz); }
    if n.x >= n.z { return hatch_threshold(local.zy, dx.zy, dy.zy); }
    return hatch_threshold(local.xy, dx.xy, dy.xy);
}

fn encode_normal(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if n.z >= 0.0 { return p; }
    return (1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    var normal = normalize(in.world_normal);
    if !is_front { normal = -normal; }

    // Espace objet en mètres : la position suit l'objet, mais l'échelle n'étire pas les traits.
    let world_from_local = get_world_from_local(in.instance_index);
    let local_from_world = get_local_from_world(in.instance_index);
    let size = vec3(
        length(world_from_local[0].xyz),
        length(world_from_local[1].xyz),
        length(world_from_local[2].xyz),
    );
    let local = (local_from_world * in.world_position).xyz * size;
    let local_normal = (transpose(world_from_local) * vec4(normal, 0.0)).xyz / size;

    let threshold = surface_hatch(in, local_normal, local);
    let softness = clamp(fwidth(threshold) * 0.7, 0.02, 0.25);

    // Clarté et lueur. Les décors fondus par `InkBatch` les portent dans leurs sommets ; un
    // personnage peut avoir ses propres couleurs, sans rapport.
    var own = vec2(ink.brightness, ink.glow);
@if(VERTEX_COLORS) {
    if ink.hatch_from_uv < 0.5 { own = vec2(own.x * in.color.r, own.y + in.color.g); }
}
    let band = to_bands(lighting(in.world_position, normal, in.position.xy, own));
    let level = floor(band);
    // Les traits du ton inférieur envahissent le bas de chaque bande.
    let darkness = 1.0 - smoothstep(0.0, ink.hatch_width, fract(band));
    let inked = smoothstep(-softness, softness, threshold - (1.0 - darkness) )
        * step(0.5, level) * step(0.001, darkness);
    let tone = level - inked;

    let depth = -(view.view_from_world * in.world_position).z;
    return vec4(tone, depth, encode_normal(normal));
}

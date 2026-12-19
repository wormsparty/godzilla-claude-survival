// Doit rester identique à `InkPost` dans render/post.rs.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct InkPost {
    survival: array<vec4<f32>, 4>,
    monster: array<vec4<f32>, 4>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    camera_forward: vec4<f32>,
    camera_position: vec4<f32>,
    moon: vec4<f32>,
    fog: vec4<f32>,
    outline: vec4<f32>,
    stain: vec4<f32>,
    finish: vec4<f32>,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> post: InkPost;

const INK = 0.0;
const SHADE = 1.0;
const AMBIENCE = 2.0;
const LIGHT = 3.0;
const FAR = 10000.0;

struct Surface {
    tone: f32,
    depth: f32,
    normal: vec3<f32>,
    position: vec3<f32>,
}

fn hash2(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash2(i), hash2(i + vec2(1.0, 0.0)), u.x),
        mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), u.x),
        u.y,
    );
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let e = vec2(0.0, 1.0);
    return mix(
        mix(mix(hash3(i + e.xxx), hash3(i + e.yxx), u.x), mix(hash3(i + e.xyx), hash3(i + e.yyx), u.x), u.y),
        mix(mix(hash3(i + e.xxy), hash3(i + e.yxy), u.x), mix(hash3(i + e.xyy), hash3(i + e.yyy), u.x), u.y),
        u.z,
    );
}

fn ray(pixel: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let ndc = vec2(pixel.x / size.x * 2.0 - 1.0, 1.0 - pixel.y / size.y * 2.0);
    return post.camera_forward.xyz
        + post.camera_right.xyz * ndc.x * post.camera_right.w
        + post.camera_up.xyz * ndc.y * post.camera_up.w;
}

fn decode_normal(e: vec2<f32>) -> vec3<f32> {
    var n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
    let t = saturate(-n.z);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

fn surface(pixel: vec2<f32>, size: vec2<f32>) -> Surface {
    let p = clamp(pixel, vec2(0.5), size - 0.5);
    let raw = textureLoad(screen, vec2<i32>(p), 0);
    var s: Surface;
    s.tone = raw.r;
    s.depth = select(raw.g, FAR, raw.g <= 0.0);
    s.normal = decode_normal(raw.ba);
    s.position = post.camera_position.xyz + ray(p, size) * s.depth;
    return s;
}

// Trame de points : un ton fractionnaire devient des points du ton supérieur.
fn halftone(tone: f32, pixel: vec2<f32>) -> f32 {
    let cell = post.outline.w * post.fog.w;
    let g = mat2x2(0.7071, 0.7071, -0.7071, 0.7071) * pixel / cell;
    let d = length(fract(g) - 0.5);
    let f = fract(tone);
    let radius = sqrt(f) * 0.72;
    return floor(tone) + smoothstep(d - 0.09, d + 0.09, radius) * step(0.02, f);
}

fn sky(d: vec3<f32>, angle: f32, aa: f32, pixel: vec2<f32>) -> f32 {
    let radius = acos(post.moon.w);
    let disk = smoothstep(radius + aa, radius - aa, angle);

    // Le ciel fonce vers le haut et le disque lunaire reste entouré d'un aplat net.
    let height = smoothstep(0.42, 0.95, d.y) * 0.75;
    let streaks = smoothstep(0.62, 0.75, noise2(vec2(atan2(d.x, -d.z) * 5.0, d.y * 46.0)))
        * smoothstep(0.0, 0.05, d.y) * smoothstep(0.34, 0.16, d.y);
    let air = halftone(AMBIENCE - max(height, streaks * 0.55), pixel);
    return mix(air, LIGHT, disk);
}

struct Edge {
    strength: f32,
    tone: f32,
}

fn find_edge(center: Surface, pixel: vec2<f32>, size: vec2<f32>) -> Edge {
    var edge = Edge(0.0, INK);
    // Le bruit suit la surface : l'épaisseur du trait ne frémit pas quand la caméra bouge.
    let wobble = noise3(center.position * (26.0 / max(center.depth, 1.0)) ) * 0.4
        + noise3(center.position * 1.7) * 0.6;
    let width = post.outline.x * post.fog.w * (1.0 + post.outline.y * (wobble * 2.0 - 1.0));
    var silhouette = 0.0;
    var crease = 0.0;
    var behind = AMBIENCE;
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.7853982;
        let n = surface(pixel + vec2(cos(a), sin(a)) * max(width, 0.8), size);
        let gap = abs(dot(n.position - center.position, center.normal));
        // Distance au plan de la surface : un sol rasant n'est pas une silhouette.
        if n.depth > center.depth * 1.012 && gap > center.depth * 0.012 {
            silhouette += 1.0;
            behind = min(behind, n.tone);
        } else if dot(n.normal, center.normal) < 0.72 {
            crease += 1.0;
        }
    }
    let near = 1.0 - smoothstep(post.outline.z * 0.5, post.outline.z, center.depth);
    let line = saturate(silhouette * 0.5);
    edge.strength = max(line, saturate(crease * 0.34) * near);
    if center.tone < 0.6 {
        // Encre sur encre : un liseré d'ambiance détache la silhouette.
        edge.tone = select(INK, AMBIENCE, behind < 0.9);
        edge.strength = line * step(behind, 0.9);
    }
    return edge;
}

fn palette(tone: f32, monster: bool) -> vec3<f32> {
    let t = clamp(tone, 0.0, 2.9999);
    let i = u32(t);
    if monster { return mix(post.monster[i], post.monster[i + 1u], fract(t)).rgb; }
    return mix(post.survival[i], post.survival[i + 1u], fract(t)).rgb;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let pixel = in.position.xy;
    let center = surface(pixel, size);
    // Une dérivée se calcule pour tous les pixels, donc hors du `if`.
    let direction = normalize(ray(pixel, size));
    let moon_angle = acos(clamp(dot(direction, post.moon.xyz), -1.0, 1.0));
    let moon_aa = max(fwidth(moon_angle), 1e-5);

    var tone = 0.0;
    if center.depth >= FAR {
        tone = sky(direction, moon_angle, moon_aa, pixel);
    } else {
        let edge = find_edge(center, pixel, size);
        tone = mix(center.tone, edge.tone, edge.strength);
        // Perspective atmosphérique par paliers, jointe par la trame.
        let haze = smoothstep(post.fog.x, post.fog.y, center.depth) * post.fog.z;
        let steps = 4.0;
        let layer = halftone(haze * steps, pixel) / steps;
        tone = mix(tone, AMBIENCE, layer);
    }

    let aspect = vec2(size.x / size.y, 1.0);
    let uv = pixel / size;
    var color: vec3<f32>;
    // Le bruit retire au plus 0.22 à la distance : en deçà, la tache n'a atteint aucun pixel.
    if post.stain.z + post.stain.w <= -0.22 {
        color = palette(tone, false);
    } else {
        let spread = distance(uv * aspect, post.stain.xy * aspect)
            + (noise2(uv * aspect * 5.0) - 0.5) * 0.34
            + (noise2(uv * aspect * 21.0) - 0.5) * 0.10;
        let stain = smoothstep(post.stain.z + post.stain.w, post.stain.z - post.stain.w, spread);
        color = mix(palette(tone, false), palette(tone, true), stain);
    }

    let grain = hash2(floor(pixel)) - 0.5 + (noise2(pixel * vec2(0.09, 0.35)) - 0.5);
    color *= 1.0 + grain * post.finish.x;
    return vec4(color, 1.0);
}

// Draws all the pictures of the app: the shelf with its covers, the table, the open book on it, and
// the strip of pages. Lengths are pixels and colours are linear.
#include <metal_stdlib>
using namespace metal;

constant float PI = 3.14159265;

struct Out {
    float4 pos [[position]];
    float2 m;     // the place in the thing that is drawn
    float2 q;     // the place above the ground
};

static float4 on_screen(float2 at, float2 size) { return float4(at.x * 2.0 / size.x - 1.0, 1.0 - at.y * 2.0 / size.y, 0.5, 1.0); }

static float box(float2 p, float2 lo, float2 hi, float r) {
    float2 d = abs(p - (lo + hi) * 0.5) - (hi - lo) * 0.5 + r;
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
}

static float cover_of(float d) { return clamp(0.5 - d, 0.0, 1.0); }

// The shadow of a box that is blurred by `soft`: how dark it is at p.
static float soft_box(float2 p, float2 lo, float2 hi, float soft) {
    float2 a = tanh((p - lo) * 1.2 / soft), b = tanh((hi - p) * 1.2 / soft);
    float2 k = max(a + b, 0.0) * 0.5;
    return k.x * k.y;
}

static float3 srgb(float3 c) { return pow(c, 2.2); }

// Half of the smallest step of the display, in a fine pattern. A slow gradient has no bands with it.
static float grain(float2 at) { return (fract(52.9829189 * fract(dot(at, float2(0.06711056, 0.00583715)))) - 0.5) / 255.0; }
static float3 dither(float3 c, float2 at) { return pow(pow(max(c, 0.0), 1.0 / 2.2) + grain(at), 2.2); }

constexpr sampler smooth_s(filter::linear, mip_filter::linear, address::clamp_to_edge, max_anisotropy(8));
constexpr sampler tile_s(filter::linear, mip_filter::linear, address::repeat, max_anisotropy(4));

// Four samples for each pixel keep the lines of a small picture sharp.
static float3 fine(texture2d<float> tex, float2 uv) {
    float2 a = dfdx(uv), b = dfdy(uv);
    return (tex.sample(smooth_s, uv + a * 0.125 + b * 0.375, bias(-1.0)).rgb + tex.sample(smooth_s, uv - a * 0.125 - b * 0.375, bias(-1.0)).rgb
        + tex.sample(smooth_s, uv + a * 0.375 - b * 0.125, bias(-1.0)).rgb + tex.sample(smooth_s, uv - a * 0.375 + b * 0.125, bias(-1.0)).rgb) * 0.25;
}

// ---------------------------------------------------------------------------------------------
// The materials. They are made one time, when the app starts.

static float hash(float2 p) {
    uint2 q = uint2(int2(p));
    uint h = q.x * 0x9E3779B1u ^ q.y * 0x85EBCA77u;
    h = (h ^ (h >> 15)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12)) * 0x297A2D39u;
    return float((h ^ (h >> 15)) & 0xFFFFu) / 65535.0;
}

// Smooth noise that repeats after `n` cells.
static float noise(float2 p, float2 n, float seed) {
    float2 i = floor(p), f = p - i;
    f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float2 a = fmod(i + n * 8.0, n), b = fmod(i + 1.0 + n * 8.0, n);
    float2 o = float2(seed * 131.0, seed * 57.0);
    return mix(mix(hash(a + o), hash(float2(b.x, a.y) + o), f.x), mix(hash(float2(a.x, b.y) + o), hash(b + o), f.x), f.y);
}

static float clouds(float2 uv, float2 n, float seed) {
    return noise(uv * n, n, seed) * 0.55 + noise(uv * n * 2.0, n * 2.0, seed + 1.0) * 0.28 + noise(uv * n * 4.0, n * 4.0, seed + 2.0) * 0.17;
}

vertex Out bake_v(uint i [[vertex_id]]) {
    Out o;
    o.m = float2(i & 1, i >> 1);
    o.q = 0.0;
    o.pos = float4(o.m.x * 2.0 - 1.0, 1.0 - o.m.y * 2.0, 0.5, 1.0);
    return o;
}

// Walnut veneer. A comic is 26 cm high, so the rings of the wood are only some pixels from each other
// here: the board is made of long fine lines, and arches show only where the slice comes near to the
// heart of the log.
fragment float4 wood_f(Out in [[stage_in]]) {
    float2 uv = in.m;
    // The lines go up and down a little on their long way.
    float y = uv.y + 0.012 * (clouds(uv, float2(2.0, 3.0), 1.0) - 0.5) + 0.0035 * (noise(uv * float2(9.0, 12.0), float2(9.0, 12.0), 2.0) - 0.5);
    float2 q = float2(uv.x, fract(y + 1.0));
    float broad = noise(q * float2(2.0, 14.0), float2(2.0, 14.0), 3.0) * 0.6 + noise(q * float2(3.0, 38.0), float2(3.0, 38.0), 4.0) * 0.4;
    float lines = noise(q * float2(5.0, 120.0), float2(5.0, 120.0), 5.0) * 0.55 + noise(q * float2(11.0, 256.0), float2(11.0, 256.0), 6.0) * 0.45;
    float fiber = noise(q * float2(34.0, 512.0), float2(34.0, 512.0), 7.0);
    // The arches.
    float deep = 0.55 + 0.50 * sin(2.0 * PI * (uv.x + 0.17)) + 0.5 * (clouds(uv, float2(3.0, 2.0), 8.0) - 0.5);
    float side = (q.y - 0.44 - 0.08 * sin(2.0 * PI * (uv.x + 0.6))) * 6.0;
    float ring = fract(length(float2(side, deep)) * 9.0 + lines * 0.5);
    float late = smoothstep(0.35, 0.90, ring) * (1.0 - smoothstep(0.93, 1.0, ring)) * smoothstep(3.2, 0.6, abs(side));
    // Pores are short dark strokes.
    float pore = smoothstep(0.70, 0.90, noise(q * float2(60.0, 400.0), float2(60.0, 400.0), 9.0));
    float tone = 0.50 + (broad - 0.5) * 0.62 + (lines - 0.5) * 0.46 + (fiber - 0.5) * 0.26 - late * 0.13 - pore * 0.12;
    float3 dark = float3(0.196, 0.140, 0.100), mid = float3(0.338, 0.246, 0.178), light = float3(0.492, 0.372, 0.272);
    float3 c = tone < 0.5 ? mix(dark, mid, smoothstep(0.0, 0.5, tone)) : mix(mid, light, smoothstep(0.5, 1.0, tone));
    return float4(srgb(c), 1.0);
}

// ---------------------------------------------------------------------------------------------
// The shelf

struct Shelf {
    float4 view;  // the size of the picture, the pixels of a point, the lower edge of the toolbar
    float4 rows;  // the height of a row, of the upper side of its board and of the front, the top of row 0
    float4 look;  // how much something from outside is over it, how dark it is, the density of the wood
};

// The wood. Each plank and each board takes its own part of the picture, so nothing repeats.
static float3 veneer(texture2d<float> wood, float2 uv, float px) {
    // The planks cut the wood, so the size of a step cannot come from the pixel beside.
    return wood.sample(tile_s, uv, level(clamp(log2(2.0 / px), 0.0, 4.0))).rgb;
}

vertex Out plane_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]]) {
    Out o;
    o.m = float2(i & 1, i >> 1) * view.xy;
    o.q = o.m;
    o.pos = on_screen(o.m, view.xy);
    return o;
}

fragment float4 shelf_f(Out in [[stage_in]], constant Shelf &s [[buffer(0)]], texture2d<float> wood [[texture(0)]]) {
    float2 at = in.pos.xy, size = float2(2048.0, 1024.0);
    float px = s.view.z, H = s.rows.x, T = s.rows.y, F = s.rows.z;
    float y = at.y - s.rows.w, n = floor(y / H), v = y - n * H;
    float wall = H - T - F, x = at.x / s.view.x * 2.0 - 1.0;
    // How large the things on the shelf are.
    float k = F / (14.0 * px);
    // The lamp hangs above the middle of the window, and the sides of the case keep some light away.
    float2 q = float2(x, (at.y - s.view.w) / (s.view.y - s.view.w));
    float lamp = mix(1.10, 0.74, smoothstep(0.15, 1.35, length(float2(q.x * 0.95, q.y * 0.80 - 0.18))));
    float side = min(at.x, s.view.x - at.x) / px;
    lamp *= 1.0 - 0.42 * exp(-side / 16.0) - 0.16 * exp(-side / 70.0);
    float3 c;
    if (v < wall) {
        // The back of the case: planks that go from the top to the floor, behind all shelves.
        float w = 132.0 * px, i = floor(at.x / w), f = at.x - i * w, r = hash(float2(i + 11.0, 3.0));
        float2 u = float2(y / px * 2.0 + r * 1531.0, f / px * 2.0 + hash(float2(i, 9.0)) * 1024.0) / size;
        float3 grain = veneer(wood, u, px);
        // The wall is calm, so the covers stand out.
        c = mix(float3(0.072, 0.040, 0.022), grain, 0.62) * float3(2.05, 1.72, 1.42) * (0.90 + 0.20 * r);
        float e = min(f, w - f) / px;
        c *= 1.0 - 0.62 * exp(-e * e * 0.9);
        c += 0.020 * exp(-pow((f / px - 2.2) / 0.8, 2.0));
        float up = v / (px * k), down = (wall - v) / (px * k);
        // The board above throws a shadow, and the light gets stronger on its way down.
        float shade = 1.0 - 0.74 * exp(-up / 9.0) - 0.34 * exp(-up / 46.0);
        shade *= 1.0 - 0.36 * exp(-down / 4.0);
        c *= shade * lamp;
    } else {
        float slide = hash(float2(n + 40.0, 7.0));
        float along = at.x / px * 2.0 + slide * 2048.0;
        if (v < wall + T) {
            float t = (v - wall) / T;
            c = veneer(wood, float2(along * 0.8, (n * 0.61 + 0.2) * size.y + t * 44.0) / size, px) * float3(3.5, 2.9, 2.35);
            c *= mix(0.40, 1.0, pow(t, 0.7)) * lamp;
            // Its polish gives a little of the lamp back.
            c += float3(0.075, 0.062, 0.048) * smoothstep(0.30, 1.0, t) * exp(-x * x * 1.6) * lamp;
        } else {
            float t = (v - wall - T) / F, d = (v - wall - T) / px;
            c = veneer(wood, float2(along, (n * 0.23 + 0.55) * size.y + d * 2.0) / size, px) * float3(3.9, 3.15, 2.45);
            // The edge is a little round: light above, dark below.
            c *= mix(1.12, 0.60, smoothstep(0.0, 1.0, t)) * lamp;
            c += float3(1.0, 0.88, 0.70) * (0.30 * exp(-d * d * 1.2) + 0.05 * exp(-d / 3.0)) * lamp;
            c *= 1.0 - 0.60 * smoothstep(F / px - 1.6, F / px, d);
        }
    }
    // Files are above the window: it says that it takes them.
    if (s.look.x > 0.0) {
        float e = min(min(at.x, s.view.x - at.x), min(at.y - s.view.w, s.view.y - at.y)) / px;
        c += float3(0.05, 0.30, 0.95) * s.look.x * (0.75 * exp(-e / 5.0) + 0.22 * exp(-e / 34.0));
    }
    return float4(dither(c * s.look.y, at), 1.0);
}

// ---------------------------------------------------------------------------------------------
// The covers on the shelf, and the small pages of the strip

struct Card {
    float4 rect;   // the place and the size
    float4 pose;   // how far its upper side leans out, how far it turns to a side, how far it comes out, its opacity
    float4 look;   // the radius of its corners, how strong the fold at its left side is, the thickness of its pages, the shadow
    float4 light;  // the place of the pointer on it, how much its gloss follows that, the blue ring around it
    float4 uv;     // where its picture starts, and its scale
    float4 paper;  // the colour of its paper, and how much the picture shows
    float4 room;   // the pixels of a point, how dark it is, 1 for a flat page without gloss, 1 for a comic with its fold at the right side
    float4 more;   // how far it leans to the right in a pile
};

// How far the shadow and the ring go.
constant float REACH = 46.0;

// A comic in a pile stands on its lower right corner.
static float2 leaned(constant Card &c, float2 p) {
    float2 foot = c.rect.xy + c.rect.zw, o = p - foot;
    float s = sin(c.more.x), k = cos(c.more.x);
    return foot + float2(o.x * k - o.y * s, o.x * s + o.y * k);
}

vertex Out shade_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Card &c [[buffer(1)]]) {
    Out o;
    float r = REACH * c.room.x;
    o.m = c.rect.xy - r + float2(i & 1, i >> 1) * (c.rect.zw + r * 2.0);
    o.q = 0.0;
    o.pos = on_screen(leaned(c, o.m), view.xy);
    return o;
}

// What a cover does to the wall and to the board: its shadow, and the ring when the keys are on it.
fragment float4 shade_f(Out in [[stage_in]], constant Card &c [[buffer(1)]]) {
    float px = c.room.x, out_of = c.pose.z / px, lean = max(c.pose.x, 0.0);
    float2 p = in.m, lo = c.rect.xy, hi = c.rect.xy + c.rect.zw;
    if (c.room.w > 0.5) lo.x -= c.look.z;
    else hi.x += c.look.z;
    // The lamp is above, so the shadow falls down. What comes nearer to the eye has a wider one.
    float far = out_of + lean * 90.0;
    // A larger cover stands farther from the wall.
    float k = c.room.z > 0.5 ? 1.0 : clamp(c.rect.w / (214.0 * px), 0.8, 1.6);
    float2 fall = float2(0.0, 2.5 * k + far * 0.55) * px;
    float wide = soft_box(p - fall, lo + float2(2.0, 3.0) * px, hi - float2(2.0, 0.0) * px, (8.5 * k + far * 0.75) * px);
    float close = soft_box(p - float2(0.0, 1.0 * px), lo, hi, 2.4 * px);
    float dark = 1.0 - (1.0 - 0.74 * wide) * (1.0 - 0.46 * close * exp(-out_of / 7.0));
    float4 out = float4(0.0, 0.0, 0.0, dark * c.look.w);
    if (c.light.w > 0.0) {
        float d = box(p, lo, hi, c.look.x) / px;
        float ring = c.light.w * (0.85 * cover_of(d - 2.6) + 0.55 * exp(-max(d - 2.0, 0.0) / 3.4));
        out = mix(out, float4(srgb(float3(0.33, 0.66, 1.0)), 1.0), clamp(ring, 0.0, 1.0));
    }
    return out;
}

// Where a place of a cover is on the screen. x starts at its fold.
static float4 card_at(constant float4 &view, constant Card &c, float2 m) {
    // It stands on its foot and leans out there, and it turns around its middle.
    float eye = c.rect.w * 4.2;
    float2 q = float2((m.x - c.rect.z * 0.5) * (c.room.w > 0.5 ? -1.0 : 1.0), m.y);
    q = leaned(c, c.rect.xy + float2(q.x + c.rect.z * 0.5, q.y)) - c.rect.xy;
    float3 p = float3(q.x - c.rect.z * 0.5, q.y - c.rect.w, 0.0);
    p = float3(p.x, p.y * cos(c.pose.x), -p.y * sin(c.pose.x));
    p = float3(p.x * cos(c.pose.y) + p.z * sin(c.pose.y), p.y, p.z * cos(c.pose.y) - p.x * sin(c.pose.y));
    p.z += c.pose.z;
    float w = 1.0 - p.z / eye;
    // The eye is in front of the middle of the cover.
    float2 mid = c.rect.xy + c.rect.zw * 0.5, at = c.rect.xy + float2(c.rect.z * 0.5, c.rect.w) + p.xy;
    float2 ndc = float2(mid.x * 2.0 / view.x - 1.0, 1.0 - mid.y * 2.0 / view.y), off = (at - mid) * 2.0 / view.xy;
    return float4(ndc.x * w + off.x, ndc.y * w - off.y, 0.5 * w, w);
}

vertex Out card_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Card &c [[buffer(1)]]) {
    Out o;
    o.m = float2(i & 1, i >> 1) * (c.rect.zw + float2(c.look.z, 0.0));
    o.q = 0.0;
    o.pos = card_at(view, c, o.m);
    return o;
}

static float crease(float x, float how) { return how * (0.26 * exp(-x * 46.0) + 0.12 * exp(-x * 12.0)); }

// What the light of the shelf does to a cover: a bend at its fold, gloss over the paper, and light on
// its upper side. `p` is the place on it in points, with x from the fold.
static float3 shelved(float3 c, float2 p, float2 size, float lean, float out, float3 pointer, bool back) {
    float2 m = p / size;
    // Its lower side is near to the dark board. A cover that leans out turns away from the lamp.
    float light = 1.0 - 0.20 * exp(-(size.y - p.y) / 9.0);
    light *= 1.0 - 0.55 * max(lean, 0.0) * (1.0 - m.y) + 0.10 * out / 24.0;
    float bend = 0.085 * exp(-pow((p.x - 5.5) / 1.6, 2.0)) + 0.16 * exp(-pow((p.x - 0.6) / 0.8, 2.0));
    c = c * light + bend * 0.66 * (0.25 + c);
    // Gloss: a wide soft light that lies over the paper. It moves when the cover moves.
    if (back) m.x = 1.0 - m.x;
    float2 lamp = mix(float2(0.24, -0.12), float2(1.0 - pointer.x, -0.15 + 0.55 * (1.0 - pointer.y)), pointer.z);
    float g = dot(m - lamp, normalize(float2(0.52, 0.85)));
    c += exp(-pow(g / 0.26, 2.0)) * mix(0.045, 0.105, pointer.z) * float3(1.0, 0.97, 0.92);
    c += 0.16 * exp(-p.y * 1.3) * float3(1.0, 0.95, 0.88);
    return c * (1.0 - 0.30 * exp(-(size.x - p.x) * 1.1));
}

fragment float4 card_f(Out in [[stage_in]], constant Card &c [[buffer(1)]], texture2d<float> tex [[texture(0)]]) {
    float px = c.room.x;
    bool back = c.room.w > 0.5;
    float2 size = c.rect.zw, m = clamp(in.m / size, 0.0, 1.0), w = max(fwidth(in.m), 1e-4);
    float3 paper = srgb(c.paper.rgb), out = paper;
    if (c.paper.w > 0.0) out = mix(paper, fine(tex, c.uv.xy + float2(back ? 1.0 - m.x : m.x, m.y) * c.uv.zw), c.paper.w);
    float edge = box(in.m, 0.0, size + float2(c.look.z, 0.0), c.look.x) / max(w.x, w.y);
    float a = cover_of(edge);
    if (c.room.z < 0.5) {
        out *= pow(1.0 - crease(m.x, c.look.y), 2.2);
        out = shelved(out, in.m / px, size / px, c.pose.x, c.pose.z / px, c.light.xyz, back);
        // The other pages show as thin lines at its open side.
        float x = in.m.x - size.x;
        if (c.look.z > 0.0 && x > -0.5) {
            float e = clamp(x / c.look.z, 0.0, 1.0);
            float3 lines = float3(pow((0.80 - 0.18 * e) * (0.90 + 0.10 * cos(x * 2.0 * PI / (1.7 * px))), 2.2));
            out = mix(out, lines, clamp(x + 0.5, 0.0, 1.0));
        }
    } else {
        // A small page has only a thin line around it.
        out *= 1.0 - 0.34 * clamp(edge + 1.5, 0.0, 1.0);
    }
    out *= c.room.y;
    a *= c.pose.w;
    return float4(out * a, a);
}

// The ribbon of a bookmark at a small page of the strip.
struct Mark {
    float4 rect;  // the place of the drawing
    float4 how;   // how much it is there, the pixels of a point
};

vertex Out mark_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Mark &k [[buffer(1)]]) {
    Out o;
    o.m = float2(i & 1, i >> 1) * k.rect.zw;
    o.q = 0.0;
    o.pos = on_screen(k.rect.xy + o.m, view.xy);
    return o;
}

// How far p is from a ribbon with the width `w` and the length `len`. Its end has a notch.
static float tongue(float2 p, float w, float len) {
    float cut = 0.46 * w * (1.0 - abs(2.0 * p.x / w - 1.0));
    return max(max(-p.x, p.x - w), max(-p.y, (p.y - (len - cut)) * 0.74));
}

// Red silk: bright in its middle, with fine threads across.
static float3 silk(float2 p, float w) {
    float x = p.x / w;
    float3 red = srgb(float3(0.74, 0.115, 0.105));
    float fold = 0.62 + 0.62 * sin(PI * clamp(x, 0.0, 1.0)) - 0.22 * smoothstep(0.62, 1.0, x);
    return red * fold * (1.0 + 0.05 * sin(p.y * 2.9)) + 0.035 * exp(-pow((x - 0.34) / 0.13, 2.0));
}

fragment float4 mark_f(Out in [[stage_in]], constant Mark &k [[buffer(1)]]) {
    float px = k.how.y, on = k.how.x;
    float2 p = in.m / px, size = k.rect.zw / px;
    // The first part comes over the upper edge of the page, then it hangs down.
    float w = size.x - 6.0, lies = 5.0;
    float2 q = p - float2(3.0, 0.0);
    float len = lies + (size.y - lies - 4.0) * on;
    float a = clamp(0.5 - tongue(q, w, len) * px, 0.0, 1.0);
    float shadow = 0.55 * clamp(0.5 - tongue(q - float2(1.0, 1.4), w, len) / 1.8, 0.0, 1.0) * smoothstep(lies - 1.0, lies + 3.0, p.y);
    float3 c = silk(q, w);
    c *= p.y < lies ? mix(0.55, 1.0, p.y / lies) : 1.0;
    c += 0.10 * exp(-pow((p.y - lies - 0.5) / 1.1, 2.0));
    c *= 1.0 - 0.30 * smoothstep(lies, size.y, p.y);
    float all = a + shadow * (1.0 - a);
    return float4(c * a, all) * smoothstep(0.0, 0.25, on);
}

// ---------------------------------------------------------------------------------------------
// The table

struct Table {
    float4 view;   // the size of the picture, the pixels of a point, the lower edge of the toolbar
    float4 look;   // how much it hides the shelf, the lower edge of the toolbar as it is now
};

fragment float4 table_f(Out in [[stage_in]], constant Table &t [[buffer(0)]], texture2d<float> wood [[texture(0)]]) {
    float2 at = in.pos.xy, size = float2(2048.0, 1024.0);
    float px = t.view.z;
    // A desk of wide boards, with a lamp over the book. It is darker than the shelf, so the pages have the
    // light, and its grain is calm.
    float w = 236.0 * px, y = at.y - t.view.w + 96.0 * px, i = floor(y / w), f = y - i * w, r = hash(float2(i + 5.0, 31.0));
    float3 grain = veneer(wood, float2(at.x / px * 1.55 + r * 1700.0, f / px * 1.55 + hash(float2(i, 17.0)) * 1024.0) / size, px);
    float3 c = mix(float3(0.066, 0.036, 0.021), grain, 0.50) * float3(1.36, 0.98, 0.74) * (0.93 + 0.14 * r);
    float e = min(f, w - f) / px;
    c *= 1.0 - 0.55 * exp(-e * e * 1.1);
    c += 0.012 * exp(-pow((f / px - 2.0) / 0.8, 2.0));
    float2 p = float2(at.x / t.view.x, (at.y - t.view.w) / (t.view.y - t.view.w)) - float2(0.5, 0.42);
    p.x *= min(t.view.x / t.view.y, 2.1) * 0.62;
    float far = length(p);
    c *= mix(1.42, 0.34, smoothstep(0.02, 1.0, far));
    // Its polish shows the lamp.
    c += float3(0.030, 0.021, 0.013) * exp(-far * far * 7.0);
    return float4(dither(c, at), 1.0) * t.look.x;
}

// The toolbar is above all that lies flat.
fragment float4 veil_f(Out in [[stage_in]], constant Table &t [[buffer(0)]]) {
    float y = (in.pos.y - t.look.y) / t.view.z;
    float a = y < 0.0 ? 0.0 : 0.50 * exp(-y / 3.2) + 0.20 * exp(-y / 11.0);
    return float4(0.0, 0.0, 0.0, a * smoothstep(34.0, 18.0, y));
}

// ---------------------------------------------------------------------------------------------
// A long rounded shape in one colour: the knob beside the shelves, and the place of a button

struct Pill {
    float4 rect;    // the place and the size
    float4 colour;  // with its opacity in it
    float4 look;    // how soft its edge is, or 0
};

vertex Out pill_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Pill &t [[buffer(1)]]) {
    Out o;
    float r = t.look.x * 2.0 + 1.0;
    o.m = t.rect.xy - r + float2(i & 1, i >> 1) * (t.rect.zw + r * 2.0);
    o.q = 0.0;
    o.pos = on_screen(o.m, view.xy);
    return o;
}

fragment float4 pill_f(Out in [[stage_in]], constant Pill &t [[buffer(1)]]) {
    float d = box(in.m, t.rect.xy, t.rect.xy + t.rect.zw, min(t.rect.z, t.rect.w) * 0.5);
    float a = t.look.x > 0.0 ? 1.0 - smoothstep(-t.look.x, t.look.x * 2.0, d) : cover_of(d);
    return t.colour * a;
}

// ---------------------------------------------------------------------------------------------
// The plate of the strip, and the bubble above a place of the page track

struct Plate {
    float4 rect;  // the place and the size
    float4 look;  // the radius of its corners, its opacity, the pixels of a point, the middle of its arrow or a negative number
    float4 more;  // how much the pages go on at its left and at its right side, 1 for the part above the pages
};

vertex Out plate_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Plate &t [[buffer(1)]]) {
    Out o;
    float r = 44.0 * t.look.z;
    o.m = t.rect.xy - r + float2(i & 1, i >> 1) * (t.rect.zw + r * 2.0);
    o.q = 0.0;
    o.pos = on_screen(o.m, view.xy);
    return o;
}

fragment float4 plate_f(Out in [[stage_in]], constant Plate &t [[buffer(1)]]) {
    float px = t.look.z;
    float2 p = in.m, lo = t.rect.xy, hi = t.rect.xy + t.rect.zw;
    float d = box(p, lo, hi, t.look.x);
    if (t.look.w >= 0.0) {
        // The arrow at its upper side.
        float2 a = p - float2(t.look.w, lo.y - 9.0 * px);
        float arrow = max((abs(a.x) - a.y) * 0.7071, a.y - 12.0 * px);
        d = min(d, arrow);
    }
    float a = cover_of(d), y = (p.y - lo.y) / t.rect.w;
    if (t.more.z > 0.5) {
        // The pages go below its sides.
        float2 side = float2(p.x - lo.x, hi.x - p.x) / px;
        float2 dark = t.more.xy * (0.50 * exp(-side / 13.0) + 0.42 * exp(-side / 3.5));
        return float4(0.0, 0.0, 0.0, (1.0 - (1.0 - dark.x) * (1.0 - dark.y)) * a * t.look.y);
    }
    float3 c = mix(srgb(float3(0.215, 0.222, 0.236)), srgb(float3(0.098, 0.102, 0.112)), smoothstep(0.0, 1.0, y));
    // Smoked glass: light at the upper edge, and a thin line around it.
    float in_px = -d / px;
    c += 0.055 * exp(-pow((in_px - 1.0) / 0.7, 2.0)) * mix(1.0, 0.25, y) + 0.010 * (1.0 - smoothstep(0.0, 0.5, y));
    c = mix(c, float3(0.0), 0.72 * clamp(1.0 - in_px, 0.0, 1.0));
    float shadow = 0.62 * soft_box(p - float2(0.0, 7.0 * px), lo, hi, 15.0 * px) + 0.30 * soft_box(p - float2(0.0, 1.0 * px), lo, hi, 3.0 * px);
    float all = mix(shadow, 0.95, a);
    return float4(dither(c, in.pos.xy) * a * 0.95, all) * t.look.y;
}

// ---------------------------------------------------------------------------------------------
// The book. In a page, x starts at the spine and y at the top.

constant uint LINES = 124, ALONG = 64;

struct Leaf {
    float4 fold;  // the direction, the start and the radius of the roll
    float4 how;   // 1 for a page from the right side and -1 for the left one, the order
};
struct Scene {
    float4 view;  // the size of the picture, the distance of the eye, the count of leaves
    float4 book;  // the spine, the top, the size of a page
    float4 tilt;  // the cosine and the sine of the turn of the book, its axis, the radius of the corners
    float4 ext;   // how far the book goes to the left and to the right in pages, the thickness of its sides
    float4 look;  // the strength of the shadow on the ground, the height above the ground, the size of a point, the brim
    float4 open;  // the part of the picture that shows: its left, top, right and bottom side
    float4 rest;  // how much the rest is hidden, the strength of the shadow around the part that shows, 1 for a book from right to left, how much of the light of the shelf is on it
    Leaf leaf[4];
};
struct Face {
    float4 uv;    // where the picture starts, and its scale
    float4 paper; // the colour, and how much the picture shows
    float4 more;  // 1 on a right side and -1 on a left one, the crease, the part of the picture
    float4 mark;  // how far the ribbon of a bookmark hangs down
};

// The light comes from the upper left side of the window. In the model of a book from right to left
// that is the right side.
static float3 sun(constant Scene &s) { return float3(s.rest.z > 0.5 ? 0.30 : -0.30, -0.42, 1.0); }

static float4 seen(constant Scene &s, float3 p, float order) {
    float d = p.x - s.tilt.z;
    float x = s.tilt.z + d * s.tilt.x + p.z * s.tilt.y;
    float z = p.z * s.tilt.x - d * s.tilt.y;
    float w = 1.0 - z / s.view.z;
    float2 c = s.view.xy * 0.5;
    float2 a = (c * w + float2(x, p.y) - c) * 2.0 / s.view.xy;
    float deep = 0.5 - (z + order * s.book.z * 0.004) / (s.book.z * 8.0);
    float4 o = float4(a.x - w, w - a.y, deep * w, w);
    // A book from right to left is the mirror of the model.
    if (s.rest.z > 0.5) o.x = -o.x;
    return o;
}

// The place in the model of a pixel of the picture.
static float2 model_at(constant Scene &s, float2 at) { return s.rest.z > 0.5 ? float2(s.view.x - at.x, at.y) : at; }

// How much of the part that shows is at the pixel, and how much of the book shows there.
static float inside(constant Scene &s, float2 at) { return cover_of(box(at, s.open.xy, s.open.zw, 2.0 * s.look.z)); }
static float shown(constant Scene &s, float2 at) { return s.rest.x > 0.0 ? mix(1.0, inside(s, at), s.rest.x) : 1.0; }

// How far the roll moves a point back that is d behind its start.
static float bend(float d, float R) { return d <= 0.0 ? 0.0 : d < PI * R ? d - R * sin(d / R) : 2.0 * d - PI * R; }

// The page is bound: this brings its root at the height y back to the spine.
static float bound(constant Leaf &l, float y) { return bend(y * l.fold.y - l.fold.z, l.fold.w); }

// Where the roll of a leaf ends at the height y: the distance from the spine in pages.
static float edge(constant Scene &s, int i, float y) {
    constant Leaf &l = s.leaf[i];
    return max((l.fold.z + l.fold.w - y * l.fold.y + bound(l, y)) / (max(l.fold.x, 0.2) * s.book.z), 0.0);
}

// How far a place is behind the left side of a book with single pages. A page goes around that side a
// little to the left of it, and then it is below the book.
static float behind(constant Scene &s, int i, float x) { return s.look.w > 0.0 ? -x - s.look.w * s.leaf[i].fold.w : -1e6; }

// How much a roll at this distance is a part of the spine.
static float near(float e) { return exp(-e * e * 70.0); }

// Shadows at the same place do not add up: the darkest one counts. Each one gives its part to a sum.
static float part(float dark) { float d = max(dark, 0.0); return d * d * d * d; }
static float light_of(float sum) { return 1.0 - sqrt(sqrt(sum)); }

// How dark it is at the place q below the leaf. `own` is for the leaf itself.
static float below(constant Scene &s, int i, float2 q, bool own) {
    constant Leaf &l = s.leaf[i];
    float2 n = l.fold.xy;
    float c = l.fold.z, R = l.fold.w, W = s.book.z;
    float2 p = float2((q.x - s.book.x) * l.how.x, q.y - s.book.y);
    p -= float2((s.rest.z > 0.5 ? -0.16 : 0.16) * l.how.x, 0.36) * R * 0.9;
    float gap = behind(s, i, p.x);
    p -= n * bound(l, p.y);
    float a = dot(p, n), soft = R * 0.95 + W * 0.004;
    // All parts of the shadow end here.
    if (max(a - c - R, gap) >= soft) return 0.0;
    // The part of the page that lies over this place.
    float2 over = p + n * (a <= c ? 2.0 * (c - a) + PI * R : c + PI * R - a);
    float d = max(box(over, float2(0.0), s.book.zw, 0.0), a - c - R);
    if (!own) {
        float x = clamp((a - c) / R, 0.0, 1.0);
        float2 low = p + n * (R * asin(x) - max(a - c, 0.0));
        d = min(d, max(box(low, float2(0.0), s.book.zw, 0.0), a - c - R));
    }
    d = max(d, gap);
    if (d >= soft) return 0.0;
    // A page that stands at the spine has no shadow on the side that it comes from.
    float gone = q.x * l.how.x > s.book.x * l.how.x ? near(edge(s, i, q.y - s.book.y)) : 0.0;
    float deep = 0.27 * smoothstep(0.0, W * 0.045, R) * (1.0 - gone);
    return deep * (1.0 - smoothstep(-soft * 0.5, soft, d));
}

// How far p is from the part of the page that is before the line `dot(p, n) = c`.
static float cut(constant Scene &s, float2 p, float2 n, float c) {
    float2 size = s.book.zw;
    float d = box(p, float2(0.0), size, s.tilt.w), over = dot(p, n) - c;
    if (dot(clamp(p, float2(0.0), size), n) <= c) return max(d, over);
    // The line in the page is the nearest side. Without it, nothing of the page is there.
    float2 way = float2(-n.y, n.x), from = n * c, by = select(way, float2(1e-5), abs(way) < 1e-5);
    float2 a = -from / by, b = (size - from) / by;
    float lo = max(min(a.x, b.x), min(a.y, b.y)), hi = min(max(a.x, b.x), max(a.y, b.y));
    return lo > hi ? 1e6 : length(p - from - way * clamp(dot(p - from, way), lo, hi));
}

// The place in the page that is above the place p when the page is folded back there.
static float2 folded(constant Leaf &l, float2 p) { return p + l.fold.xy * (2.0 * (l.fold.z - dot(p, l.fold.xy)) + PI * l.fold.w); }

// How far p is from the part of the page that is folded back. It starts at the side of the roll.
static float flap(constant Scene &s, constant Leaf &l, float2 p) { return cut(s, folded(l, p), -l.fold.xy, -l.fold.z - (PI - 1.0) * l.fold.w); }

// How far the place p of the ground is from a leaf as it is now: from the part that still lies on
// its side and from the part that is folded back. Below it, it is negative.
static float2 shape(constant Scene &s, int i, float2 p) {
    constant Leaf &l = s.leaf[i];
    float2 m = float2(p.x * l.how.x, p.y);
    float gap = behind(s, i, m.x);
    m -= l.fold.xy * bound(l, m.y);
    return max(float2(cut(s, m, l.fold.xy, l.fold.z + l.fold.w), flap(s, l, m)), gap);
}

// How dark the part that is folded back makes the ground. It is high above it, so its shadow falls away
// from the light. The part that still lies has no more shadow than the book.
static float under(constant Scene &s, int i, float2 p) {
    constant Leaf &l = s.leaf[i];
    float R = l.fold.w, W = s.book.z;
    p -= float2(s.rest.z > 0.5 ? -0.30 : 0.30, 0.42) * 2.0 * R;
    float2 m = float2(p.x * l.how.x, p.y);
    float gap = behind(s, i, m.x);
    m -= l.fold.xy * bound(l, m.y);
    float soft = R * 0.95 + W * 0.004;
    return 0.27 * smoothstep(0.0, W * 0.045, R) * (1.0 - smoothstep(-soft * 0.5, soft, max(flap(s, l, m), gap)));
}

// The shadow on the ground. `d` and `close` are the distances for its two parts: one is wide and
// soft, the other one is near and hard.
static float drop(constant Scene &s, float d, float close) {
    float up = s.look.y, wide = s.book.w * (0.030 + up * 0.07);
    float soft = 0.62 * (1.0 - smoothstep(-wide, wide * 1.6, d));
    return 1.0 - (1.0 - soft) * (1.0 - 0.45 * exp(-max(close, 0.0) / (2.5 * s.look.z)) * (1.0 - up));
}

vertex Out ground_v(uint i [[vertex_id]], constant Scene &s [[buffer(0)]]) {
    float2 k = float2(i & 1, i >> 1);
    float2 q = float2(s.book.x + (k.x * 2.0 - 1.0) * s.book.z * 1.7, s.book.y + (k.y * 1.8 - 0.4) * s.book.w);
    Out o;
    // The shadow of the part that shows can be anywhere in the window.
    if (s.rest.y > 0.0 && abs(s.tilt.y) < 1e-4) q = k * s.view.xy;
    o.pos = seen(s, float3(q, 0.0), 0.0);
    o.m = q - s.book.xy;
    o.q = q;
    return o;
}

fragment float4 ground_f(Out in [[stage_in]], constant Scene &s [[buffer(0)]]) {
    float2 p = in.m;
    float2 at = model_at(s, in.pos.xy);
    float W = s.book.z, H = s.book.w, px = s.look.z, up = s.look.y;
    // Nobody sees the ground below the pages. At their edges some pixels stay.
    float inner = box(p, float2(-W * s.ext.x, 0.0), float2(W * s.ext.y, H), 0.0) + s.tilt.w + 4.0;
    if (s.rest.x > 0.0) inner = max(inner, box(at, s.open.xy, s.open.zw, 2.0 * px) + 1.0);
    if (inner < 0.0) return float4(0.0);
    float2 lo = float2(-W * s.ext.x - max(s.ext.z, 0.0), 0.0), hi = float2(W * s.ext.y + max(s.ext.w, 0.0), H);
    float2 far = p - float2((s.rest.z > 0.5 ? -1.0 : 1.0) * H * 0.004, H * (0.014 + up * 0.05)), close = p - float2(0.0, px);
    float dark = drop(s, box(far, lo, hi, s.tilt.w), box(close, lo, hi, s.tilt.w));
    // A page in the air has the shadow of its own shape.
    // Farther away a page gives no such shadow.
    float wide = max(H * (0.048 + up * 0.112), 25.0 * px) + H * (0.03 + up * 0.10);
    for (int i = 0; i < int(s.view.w); i++) {
        float2 a = shape(s, i, far);
        if (min(a.x, a.y) > wide) continue;
        float2 b = shape(s, i, close);
        // The part that is folded back is in the air. Its shadow is full only when it lies down.
        float down = 1.0 - 0.75 * smoothstep(0.0, W * 0.10, s.leaf[i].fold.w);
        dark = max(dark, max(drop(s, a.x, b.x), drop(s, a.y, b.y) * down));
    }
    float light = 1.0 - dark * s.look.x;
    float sum = 0.0;
    for (int i = 0; i < int(s.view.w); i++) sum += part(under(s, i, p));
    light *= light_of(sum);
    // The other pages show as thin lines at the sides of the book.
    float paper = 0.0, tone = 1.0;
    for (int k = 0; k < 2; k++) {
        float t = k == 0 ? s.ext.w : s.ext.z;
        if (t <= 0.0) continue;
        float x = (k == 0 ? p.x : -p.x) - W;
        float e = max(x, 0.0) / t;
        float cover = cover_of(box(float2(x, p.y), float2(-W * 0.5, 0.0), float2(t, H), 0.0));
        if (cover > paper) {
            paper = cover;
            tone = (0.80 - 0.18 * e) * (0.90 + 0.10 * cos(x * 2.0 * PI / (1.7 * px)));
        }
    }
    float a = 1.0 - pow(light, 2.2);
    float noise = fract(sin(dot(at, float2(12.9898, 78.233))) * 43758.5453) - 0.5;
    a = clamp(a + noise / 255.0 * smoothstep(0.0, 0.02, a), 0.0, 1.0);
    float ink = pow(tone, 2.2) * pow(light, 0.6);
    float4 out = float4(float3(ink) * paper, paper + (1.0 - paper) * a);
    if (s.rest.x > 0.0) {
        // The part that shows has a shadow of its own.
        float wide = 11.0 * px;
        float d = box(at - float2(0.0, 4.0 * px), s.open.xy, s.open.zw, 2.0 * px);
        float deep = 0.5 * (1.0 - smoothstep(-wide, wide * 1.8, d)) * s.look.x * s.rest.y * (1.0 - inside(s, at));
        out *= shown(s, at);
        out.a += (1.0 - out.a) * (1.0 - pow(1.0 - deep, 2.2));
    }
    return out;
}

// The ribbon of a bookmark lies on the page near its outer upper corner, so it rolls with the page.
static float3 marked(constant Scene &s, constant Face &f, float3 c, float2 m) {
    if (f.mark.x <= 0.0) return c;
    float W = s.book.z, w = W * 0.046;
    float2 p = float2(m.x * W - W * 0.885, m.y * s.book.w + W * 0.012);
    float len = W * 0.150 * f.mark.x, fine = max(fwidth(p.x), fwidth(p.y));
    float dark = 0.42 * clamp(0.5 - tongue(p - float2(0.006, 0.007) * W, w, len) / (0.012 * W), 0.0, 1.0);
    c *= 1.0 - dark * smoothstep(0.0, 0.03 * W, p.y);
    float a = clamp(0.5 - tongue(p, w, len) / fine, 0.0, 1.0);
    // It comes out from behind the edge of the page.
    float3 red = silk(p * (9.0 / w), 9.0) * (0.62 + 0.38 * smoothstep(0.0, 0.05 * W, p.y));
    return mix(c, red, a);
}

static float3 picture(constant Scene &s, constant Face &f, texture2d<float> tex, float2 m) {
    float3 paper = srgb(f.paper.rgb);
    if (f.paper.w <= 0.0) return paper;
    // In the mirror the picture keeps its own left and right sides.
    bool own = (f.more.x > 0.0) != (s.rest.z > 0.5);
    float2 uv = f.uv.xy + (own ? m : float2(1.0 - m.x, m.y)) * f.uv.zw;
    float3 c = fine(tex, uv);
    float2 w = max(fwidth(uv), 1e-6);
    float2 lo = clamp((uv - float2(f.more.z, 0.0)) / w + 1.0, 0.0, 1.0), hi = clamp((float2(f.more.w, 1.0) - uv) / w + 1.0, 0.0, 1.0);
    return mix(paper, c, f.paper.w * lo.x * lo.y * hi.x * hi.y);
}

// How far the rolls at the spine cover a side. The page goes down there and not at the spine,
// so its shadow moves with a leaf that starts or lands.
static float root(constant Scene &s, float side, float y, int but) {
    float out = 0.0;
    for (int i = 0; i < int(s.view.w); i++) {
        if (i == but || s.leaf[i].how.x != side) continue;
        float e = edge(s, i, y);
        out = max(out, e * near(e));
    }
    return out;
}

static float corners(constant Scene &s, float2 m) {
    float r = s.tilt.w;
    if (r <= 0.0) return 1.0;
    // Between two pages there is no corner.
    float2 lo = float2(s.ext.x > 0.01 && s.ext.y > 0.01 ? -s.book.z : 0.0, 0.0);
    float2 d = abs(m - (lo + s.book.zw) * 0.5) - (s.book.zw - lo) * 0.5 + r;
    return d.x > 0.0 && d.y > 0.0 ? cover_of(length(d) - r) : 1.0;
}

vertex Out page_v(uint i [[vertex_id]], constant Scene &s [[buffer(0)]], constant Face &f [[buffer(1)]]) {
    Out o;
    o.m = float2(i & 1, i >> 1) * s.book.zw;
    o.q = float2(s.book.x + o.m.x * f.more.x, s.book.y + o.m.y);
    o.pos = seen(s, float3(o.q, 0.0), 0.0);
    return o;
}

fragment float4 page_f(Out in [[stage_in]], constant Scene &s [[buffer(0)]], constant Face &f [[buffer(1)]], texture2d<float> tex [[texture(0)]]) {
    float2 m = in.m / s.book.zw;
    float sum = part(crease(max(m.x - root(s, f.more.x, in.m.y, -1), 0.0), f.more.y));
    for (int i = 0; i < int(s.view.w); i++) sum += part(below(s, i, in.q, false));
    float light = light_of(sum);
    float a = corners(s, in.m) * shown(s, model_at(s, in.pos.xy));
    float3 c = marked(s, f, picture(s, f, tex, m), m) * pow(light, 2.2);
    // A cover that comes from the shelf or goes back there still has some of its light.
    if (s.rest.w > 0.0) c = mix(c, shelved(c, in.m / s.look.z, s.book.zw / s.look.z, 0.0, 0.0, 0.0, s.rest.z > 0.5), s.rest.w);
    return float4(c * a, a);
}

// The net of a leaf lies along its roll. `line` tells how far each of its lines is in the direction
// of the roll, and a line goes from one edge of the page to the other one. `far` puts it below its place.
static Out net(uint i, constant Scene &s, int at, constant float *line, float far) {
    uint2 g = uint2(i % LINES, i / LINES);
    constant Leaf &l = s.leaf[at];
    Out o;
    float2 n = l.fold.xy, size = s.book.zw;
    float there = line[g.x];
    float2 way = float2(-n.y, n.x), from = n * there;
    float lo = -from.y / n.x, hi = (size.y - from.y) / n.x;
    if (abs(n.y) > 1e-4) {
        float2 e = float2(from.x, from.x - size.x) / n.y;
        lo = max(lo, min(e.x, e.y));
        hi = min(hi, max(e.x, e.y));
    }
    hi = max(hi, lo);
    o.m = clamp(from + way * mix(lo, hi, float(g.y) / float(ALONG)), float2(0.0), size);
    float R = l.fold.w, d = dot(o.m, n) - l.fold.z, a = d / R;
    float3 p = float3(o.m + n * (bound(l, o.m.y) - bend(d, R)), R * (1.0 - cos(clamp(a, 0.0, PI))));
    float brim = s.look.w * R;
    if (brim > 0.0) {
        // The root of the page stays down at the spine. The page goes around the left side of the book,
        // and the part of it that is below the book does not show.
        p.z = max(p.z - R * (1.0 - cos(clamp((o.m.y * n.y - l.fold.z) / R, 0.0, PI))), 0.0);
        float turn = clamp(-p.x / brim, 0.0, PI * 0.5);
        if (p.x < 0.0) p = float3(-brim * sin(turn), p.y, p.z * cos(turn));
    }
    o.q = float2(s.book.x + p.x * l.how.x, s.book.y + p.y);
    // On the right side the first leaf is on top, on the left side the last one is.
    float side = (a < PI * 0.5 ? 1.0 : -1.0) * l.how.x;
    o.pos = seen(s, float3(o.q, p.z), 4.0 - side * l.how.y - far);
    return o;
}

vertex Out leaf_v(uint i [[vertex_id]], constant Scene &s [[buffer(0)]], constant int &at [[buffer(2)]], constant float *line [[buffer(3)]]) { return net(i, s, at, line, 0.0); }

// Only the depth of a leaf. All that lies below it needs no work. It is a little too deep, so the leaf
// itself always comes through.
vertex Out mask_v(uint i [[vertex_id]], constant Scene &s [[buffer(0)]], constant int &at [[buffer(2)]], constant float *line [[buffer(3)]]) { return net(i, s, at, line, 0.25); }

fragment void mask_f(Out in [[stage_in]], constant Scene &s [[buffer(0)]]) {
    // What lies below a round corner shows.
    if (corners(s, in.m) < 1.0) discard_fragment();
}

fragment float4 leaf_f(Out in [[stage_in]], bool front [[front_facing]], constant Scene &s [[buffer(0)]], constant Face *f [[buffer(1)]],
    constant int &at [[buffer(2)]], texture2d<float> right [[texture(0)]], texture2d<float> left [[texture(1)]]) {
    constant Leaf &l = s.leaf[at];
    bool mirror = s.rest.z > 0.5;
    // A mirror changes the front side of every triangle.
    bool face_up = front != mirror;
    float2 m = in.m / s.book.zw, n = l.fold.xy;
    float R = l.fold.w, d = dot(in.m, n) - l.fold.z, a = clamp(d / R, 0.0, PI);
    // The top is the side that showed before the turn.
    bool top = face_up == (l.how.x > 0.0);
    bool is_right = top == (l.how.x > 0.0);
    float3 c = is_right ? marked(s, f[0], picture(s, f[0], right, m), m) : marked(s, f[1], picture(s, f[1], left, m), m);
    float3 N = float3(-sin(a) * n.x * l.how.x, -sin(a) * n.y, cos(a)) * (top ? 1.0 : -1.0);
    float2 q = float2((in.q.x - s.book.x) * l.how.x, in.q.y - s.book.y);
    float e = edge(s, at, q.y), here = near(e);
    // How far the page has gone around the left side of the book.
    float round = 0.0;
    if (s.look.w > 0.0) {
        round = clamp(-q.x / (s.look.w * R), 0.0, 1.0);
        float up = sqrt(1.0 - round * round);
        N = float3(N.x * up - N.z * round, N.y, N.x * round + N.z * up);
        here = 0.0;
    }
    float deep = is_right ? f[0].more.y : f[1].more.y;
    float3 L = sun(s);
    // The side of the fold is as dark as the middle of the book. While the page comes to the spine,
    // the shadow of the middle takes its place, and the amount stays the same.
    float fold = 0.38 * (1.0 - clamp(dot(N, L), 0.0, 1.0));
    if (top) fold = max(fold, 0.30 * smoothstep(0.0, PI * 0.5, a));
    fold = max(fold, 0.34 * round * round * round);
    float sum = part(fold * (1.0 - here));
    if (top) {
        sum += part(crease(max(m.x - root(s, l.how.x, q.y, at), 0.0), deep));
        sum += part(below(s, at, in.q, true) * (1.0 - smoothstep(0.0, R * 0.5, d)));
    } else sum += part(crease(max(e - q.x / s.book.z, 0.0), deep * here));
    for (int i = 0; i < int(s.view.w); i++) {
        if (i == at) continue;
        // Only the leaves above give a shadow. On the right side the first leaf is on top, and in the
        // part that is folded back the order is the other one. Only the part of the other leaf that is
        // folded back too is above that part.
        float back = smoothstep(PI * 0.35, PI * 0.65, a);
        bool first = (i < at) == (l.how.x > 0.0);
        sum += part(below(s, i, in.q, !first) * (first ? 1.0 - back : back));
    }
    float light = light_of(sum);
    float3 H = normalize(normalize(L) + float3(0.0, 0.0, 1.0));
    float shine = 0.09 * pow(max(dot(N, H), 0.0), 50.0) * sin(a);
    float o = corners(s, in.m) * shown(s, model_at(s, in.pos.xy));
    return float4((c * pow(light, 2.2) + shine) * o, o);
}

// ---------------------------------------------------------------------------------------------
// The open upper corner of a comic: a red sash for a new one, and the ribbon of one that somebody reads

struct Tag {
    float4 size;  // the width of the comic, the pixels of a unit, how much of the sash and of the ribbon is there
    float4 how;   // the opacity, 1 for a fold at the right side, the form of the word
};

static float2 tag_place(uint i, constant Tag &t) { return float2(t.size.x, 0.0) + (float2(i & 1, i >> 1) * 74.0 + float2(-66.0, -8.0)) * t.size.y; }

vertex Out tag_v(uint i [[vertex_id]], constant float4 &view [[buffer(0)]], constant Card &c [[buffer(1)]], constant Tag &t [[buffer(2)]]) {
    Out o;
    o.m = tag_place(i, t);
    o.q = 0.0;
    o.pos = card_at(view, c, o.m);
    return o;
}

vertex Out tag_page_v(uint i [[vertex_id]], constant Scene &s [[buffer(0)]], constant Tag &t [[buffer(2)]]) {
    Out o;
    o.m = tag_place(i, t);
    o.q = 0.0;
    o.pos = seen(s, float3(s.book.xy + o.m, 0.0), 0.0);
    return o;
}

static float4 over(float4 below, float3 c, float a) { return float4(c * a, a) + below * (1.0 - a); }

fragment float4 tag_f(Out in [[stage_in]], constant Tag &t [[buffer(2)]], texture2d<float> word [[texture(0)]]) {
    // From the corner: x to the fold, and y down.
    float2 p = float2(t.size.x - in.m.x, in.m.y) / t.size.y;
    float w = max(max(fwidth(p.x), fwidth(p.y)), 1e-4), on_cover = clamp(0.5 + min(p.x, p.y) / w, 0.0, 1.0);
    float4 out = 0.0;
    if (t.size.w > 0.0) {
        // It comes out of the pages, over the upper edge of the cover.
        float wide = 13.0, len = 2.4 + 40.0 * t.size.w;
        float2 q = float2(p.x - 12.0, p.y + 2.4);
        out = over(out, 0.0, 0.50 * clamp(0.5 - tongue(q - float2(-0.6, 1.6), wide, len) / 2.4, 0.0, 1.0) * on_cover);
        float3 c = silk(float2(wide - q.x, q.y) * (9.0 / wide), 9.0) * mix(0.55, 1.0, smoothstep(0.0, 2.4, q.y));
        c += 0.10 * exp(-pow((q.y - 3.2) / 1.0, 2.0));
        out = over(out, c, clamp(0.5 - tongue(q, wide, len) / w, 0.0, 1.0));
    }
    if (t.size.z > 0.0) {
        // The sash goes around the corner. Without it, it lies beyond the corner.
        float mid = 26.0 - 44.0 * (1.0 - t.size.z), half_w = 8.2, edge = 2.4;
        float d = (p.x + p.y) * 0.70711, along = (p.y - p.x) * 0.70711, far = mid + half_w;
        out = over(out, 0.0, 0.46 * exp(-max(abs(d - mid - 0.8) - half_w, 0.0) / 1.9) * on_cover);
        // Its two ends go behind the comic.
        float back = min(max(max(p.y, p.x - far * 1.41421 - edge), far - d), max(max(p.x, p.y - far * 1.41421 - edge), far - d));
        out = over(out, srgb(float3(0.40, 0.05, 0.04)), clamp(0.5 - back / w, 0.0, 1.0));
        float q = (d - mid) / half_w, end = min(p.x, p.y);
        float3 c = mix(srgb(float3(0.93, 0.25, 0.19)), srgb(float3(0.74, 0.10, 0.08)), smoothstep(-1.0, 1.0, q));
        c *= 1.0 - 0.45 * exp(-max(end + edge, 0.0) / 2.6);
        c += float3(0.10, 0.045, 0.035) * exp(-pow((along + 4.0) / 11.0, 2.0)) * (1.0 - 0.5 * abs(q));
        // A fine light line near each side.
        c = mix(c, float3(1.0, 0.80, 0.74), 0.42 * clamp(0.5 - (abs(abs(d - mid) - half_w + 1.4) - 0.30) / w, 0.0, 1.0));
        float high = 10.4;
        float2 uv = float2((t.how.y > 0.5 ? -along : along) / (high * t.how.z), (d - mid) / high) + 0.5;
        float2 in_word = step(abs(uv - 0.5), float2(0.5));
        float here = in_word.x * in_word.y;
        c *= 1.0 - 0.45 * here * word.sample(smooth_s, uv + float2(0.0, 0.055), bias(-0.7)).r;
        c = mix(c, float3(0.97, 0.95, 0.93), here * word.sample(smooth_s, uv, bias(-0.7)).r);
        float shape = max(abs(d - mid) - half_w, -edge - end);
        out = over(out, c, clamp(0.5 - shape / w, 0.0, 1.0));
    }
    return out * t.how.x;
}

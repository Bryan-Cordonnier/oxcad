struct Uniforms {
    right: vec4f,
    up: vec4f,
    eye: vec4f,
    // Half depth range in w.
    center: vec4f,
    // Half size of the view in mm, then in pixels.
    half_size: vec4f,
    part: vec4f,
    line: vec4f,
    hover: vec4f,
    selected: vec4f,
    // Hovered face, then hovered edge; -1 for none.
    picked: vec4f,
    // Half width of a line in pixels, how far lines come forward in mm.
    lines: vec4f,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

fn project(p: vec3f, forward: f32) -> vec4f {
    let d = p - u.center.xyz;
    let depth = dot(d, u.eye.xyz) + forward;
    return vec4f(dot(d, u.right.xyz) / u.half_size.x, dot(d, u.up.xyz) / u.half_size.y, 0.5 - depth / (2.0 * u.center.w), 1.0);
}

struct Point {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) @interpolate(flat) id: f32,
    @location(2) @interpolate(flat) chosen: f32,
};

@vertex fn face_vertex(@location(0) position: vec3f, @location(1) normal: vec3f, @location(2) id: f32, @location(3) chosen: f32) -> Point {
    return Point(project(position, 0.0), normal, id, chosen);
}

@fragment fn face_color(p: Point) -> @location(0) vec4f {
    let n = normalize(p.normal);
    // Lit from above the left shoulder: the light follows the eye, so no face is ever black.
    let light = normalize(u.eye.xyz + 0.5 * u.up.xyz - 0.4 * u.right.xyz);
    let shade = 0.35 + 0.65 * max(dot(n, light), 0.0);
    var color = u.part.rgb;
    if p.id == u.picked.x { color = mix(color, u.hover.rgb, 0.45); }
    if p.chosen > 0.5 { color = mix(color, u.selected.rgb, 0.75); }
    return vec4f(color * shade, 1.0);
}

struct LinePoint {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) color: vec3f,
};

@vertex fn line_vertex(@builtin(vertex_index) i: u32, @location(0) a: vec3f, @location(1) b: vec3f, @location(2) id: f32, @location(3) chosen: f32) -> LinePoint {
    var corners = array<vec2f, 6>(vec2f(0, -1), vec2f(1, -1), vec2f(1, 1), vec2f(0, -1), vec2f(1, 1), vec2f(0, 1));
    let corner = corners[i];
    let ends = array<vec4f, 2>(project(a, u.lines.y), project(b, u.lines.y));
    let along = (ends[1].xy - ends[0].xy) * u.half_size.zw;
    let length = max(length(along), 0.0001);
    var width = u.lines.x;
    var color = u.line.rgb;
    if id == u.picked.y { width *= 2.2; color = u.hover.rgb; }
    if chosen > 0.5 { width *= 2.2; color = u.selected.rgb; }
    let across = vec2f(-along.y, along.x) / length * corner.y;
    // A little longer than the segment, to close the corners.
    let beyond = along / length * (corner.x * 2.0 - 1.0) * 0.5;
    var p = mix(ends[0], ends[1], corner.x);
    p = vec4f(p.xy + (across + beyond) * width / u.half_size.zw, p.zw);
    return LinePoint(p, color);
}

@fragment fn line_color(p: LinePoint) -> @location(0) vec4f {
    return vec4f(p.color, 1.0);
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
};

@vertex fn copy_vertex(@builtin(vertex_index) i: u32) -> Corner {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Corner(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment fn copy_color(c: Corner) -> @location(0) vec4f {
    return textureSample(image, image_sampler, c.uv);
}

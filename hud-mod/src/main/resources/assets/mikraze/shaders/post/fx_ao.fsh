#version 330
// Ambient occlusion: darker corners, cracks and the ground under things, from the depth buffer.
#moj_import <mikraze:fx.glsl>

uniform sampler2D DepthSampler;

in vec2 texCoord;
out vec4 fragColor;

const int SAMPLES = 10;

void main() {
    float d = texture(DepthSampler, texCoord).r;
    if (fx_sky(d)) { fragColor = vec4(1.0); return; }
    vec3 p = fx_view(texCoord, d);
    // The surface's facing, from its neighbours.
    vec2 px = Screen.zw * 2.0;
    vec3 px1 = fx_view(texCoord + vec2(px.x, 0.0), texture(DepthSampler, texCoord + vec2(px.x, 0.0)).r);
    vec3 px0 = fx_view(texCoord - vec2(px.x, 0.0), texture(DepthSampler, texCoord - vec2(px.x, 0.0)).r);
    vec3 py1 = fx_view(texCoord + vec2(0.0, px.y), texture(DepthSampler, texCoord + vec2(0.0, px.y)).r);
    vec3 py0 = fx_view(texCoord - vec2(0.0, px.y), texture(DepthSampler, texCoord - vec2(0.0, px.y)).r);
    vec3 dx = abs(px1.z - p.z) < abs(p.z - px0.z) ? px1 - p : p - px0;
    vec3 dy = abs(py1.z - p.z) < abs(p.z - py0.z) ? py1 - p : p - py0;
    vec3 n = normalize(cross(dx, dy));
    if (dot(n, p) > 0.0) n = -n;

    float dist = length(p);
    float radius = mix(0.55, 1.6, clamp(dist / 48.0, 0.0, 1.0));
    float spin = fx_noise(gl_FragCoord.xy) * 6.2831853;
    vec3 t = normalize(cross(n, abs(n.y) < 0.9 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0)));
    vec3 b = cross(n, t);
    float occ = 0.0;
    for (int i = 0; i < SAMPLES; i++) {
        float f = (float(i) + 0.5) / float(SAMPLES);
        float a = spin + float(i) * 2.399963;          // golden-angle spiral
        float r = sqrt(f);
        vec3 h = vec3(cos(a) * r, sin(a) * r, sqrt(1.0 - f));
        vec3 s = p + (t * h.x + b * h.y + n * h.z) * radius * mix(0.25, 1.0, f * f);
        vec3 sp = fx_screen(s);
        if (sp.x < 0.0 || sp.x > 1.0 || sp.y < 0.0 || sp.y > 1.0) continue;
        float sd = texture(DepthSampler, sp.xy).r;
        vec3 q = fx_view(sp.xy, sd);
        float range = smoothstep(0.0, 1.0, radius / max(abs(p.z - q.z), 0.001));
        occ += (q.z >= s.z + 0.03 ? 1.0 : 0.0) * range;
    }
    float ao = 1.0 - occ / float(SAMPLES);
    ao = mix(1.0, ao, 1.0 - smoothstep(64.0, 160.0, dist));  // fade far away
    fragColor = vec4(ao, ao, ao, 1.0);
}

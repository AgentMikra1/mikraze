#version 330
// The last pass: bloom, sun rays, colour grading, sharpening and vignette.
#moj_import <mikraze:fx.glsl>

uniform sampler2D SceneSampler;
uniform sampler2D BloomSampler;
uniform sampler2D BloomWideSampler;
uniform sampler2D RaysSampler;

in vec2 texCoord;
out vec4 fragColor;

vec3 grade(vec3 c) {
    // exposure
    c *= Look.z;
    // white balance: warm or cool
    c *= vec3(1.0 + Grade.y * 0.10, 1.0 + Grade.y * 0.015, 1.0 - Grade.y * 0.12);
    // teal shadows, orange highlights
    float l = fx_luma(c);
    vec3 split = mix(vec3(-0.02, 0.01, 0.035), vec3(0.04, 0.012, -0.03), smoothstep(0.15, 0.75, l));
    c += split * Grade.z;
    // gentle film curve: keeps highlights from clipping hard
    c = max(c, 0.0);
    c = c * (1.0 + c / 6.0) / (1.0 + c * 0.55) * 1.35;
    // contrast around middle grey
    c = (c - 0.45) * Grade.x + 0.45;
    // saturation with vibrance (dull colours get more)
    l = fx_luma(c);
    float sat = max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
    c = mix(vec3(l), c, Look.w * (1.0 + (1.0 - sat) * 0.25 * (Look.w - 1.0)));
    return c;
}

void main() {
    vec2 t = Screen.zw;
    vec3 c = texture(SceneSampler, texCoord).rgb;
    // Sharpen: compare with the 4 neighbours (stronger where there's less contrast already)
    if (Look.x > 0.0) {
        vec3 n = texture(SceneSampler, texCoord + vec2(0.0, -t.y)).rgb;
        vec3 s = texture(SceneSampler, texCoord + vec2(0.0, t.y)).rgb;
        vec3 e = texture(SceneSampler, texCoord + vec2(t.x, 0.0)).rgb;
        vec3 w = texture(SceneSampler, texCoord + vec2(-t.x, 0.0)).rgb;
        vec3 mn = min(c, min(min(n, s), min(e, w)));
        vec3 mx = max(c, max(max(n, s), max(e, w)));
        vec3 amp = clamp(min(mn, 1.0 - mx) / max(mx, 1e-4), 0.0, 1.0);
        vec3 k = -sqrt(amp) * mix(0.08, 0.2, Look.x);
        c = clamp((c + (n + s + e + w) * k) / (1.0 + 4.0 * k), 0.0, 1.0);
    }
    vec3 b1 = texture(BloomSampler, texCoord).rgb, b2 = texture(BloomWideSampler, texCoord).rgb;
    vec3 bloom = b1 * b1 * 0.6 + b2 * b2 * 0.7;
    c += bloom * Strength.w;
    float rays = texture(RaysSampler, texCoord).r;
    rays = rays * rays / 3.0;
    vec3 sunCol = mix(vec3(1.0, 0.55, 0.25), vec3(1.0, 0.88, 0.7), clamp(Sun.w * 3.0, 0.0, 1.0));
    c += sunCol * rays * Strength.z * 2.6 * World.x * (1.0 - World.y) * (1.0 - 0.7 * World.z);
    c = grade(c);
    // Vignette
    vec2 v = texCoord - 0.5;
    v.x *= Screen.x * Screen.w;
    c *= 1.0 - Look.y * smoothstep(0.35, 0.95, length(v) * 1.15);
    // dither against banding
    c += (fx_noise(gl_FragCoord.xy) - 0.5) / 255.0;
    fragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}

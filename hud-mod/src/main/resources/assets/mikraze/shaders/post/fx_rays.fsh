#version 330
// Sun rays: light from the sky streaming past blocks, toward the sun.
#moj_import <mikraze:fx.glsl>

uniform sampler2D SceneSampler;
uniform sampler2D DepthSampler;

in vec2 texCoord;
out vec4 fragColor;

const int STEPS = 32;

float skyLight(vec2 uv) {
    float d = texture(DepthSampler, uv).r;
    if (!fx_sky(d)) return 0.0;
    vec2 a = (uv - Sun.xy) * vec2(Screen.x * Screen.w, 1.0);
    return exp(-dot(a, a) * 3.0) * (0.5 + 0.5 * fx_luma(texture(SceneSampler, uv).rgb));
}

void main() {
    if (Sun.z < 0.5 || Strength.z <= 0.0) { fragColor = vec4(0.0, 0.0, 0.0, 1.0); return; }
    vec2 delta = (Sun.xy - texCoord) / float(STEPS) * 0.9;
    vec2 uv = texCoord + delta * fx_noise(gl_FragCoord.xy);
    float sum = 0.0, decay = 1.0;
    for (int i = 0; i < STEPS; i++) {
        sum += skyLight(uv) * decay;
        decay *= 0.965;
        uv += delta;
    }
    float rays = sum / float(STEPS);
    float r = sqrt(clamp(rays * 3.0, 0.0, 1.0)) + (fx_noise(gl_FragCoord.xy) - 0.5) / 255.0;
    fragColor = vec4(r, r, r, 1.0);
}

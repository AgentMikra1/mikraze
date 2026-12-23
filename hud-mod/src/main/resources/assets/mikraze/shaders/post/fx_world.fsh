#version 330
// The world pass (before your hand is drawn): ambient occlusion and atmospheric haze.
#moj_import <mikraze:fx.glsl>

uniform sampler2D SceneSampler;
uniform sampler2D DepthSampler;
uniform sampler2D AoSampler;

in vec2 texCoord;
out vec4 fragColor;

void main() {
    vec3 c = texture(SceneSampler, texCoord).rgb;
    float d = texture(DepthSampler, texCoord).r;
    if (fx_sky(d)) { fragColor = vec4(c, 1.0); return; }
    vec3 p = fx_view(texCoord, d);
    float dist = length(p);

    // Ambient occlusion: deeper in shade than in bright light.
    float ao = texture(AoSampler, texCoord).r;
    float shade = mix(1.0, ao, Strength.x * mix(1.0, 0.75, fx_luma(c)));
    c *= shade;

    // Haze: distant land fades into the sky, warmer toward the sun.
    float rd = max(FogTint.a, 32.0);
    float haze = 1.0 - exp(-max(dist - rd * 0.3, 0.0) / (rd * 1.4));
    haze *= Strength.y * (0.55 + 0.45 * World.z);
    vec3 dir = normalize(p);
    vec3 sunDir = normalize(fx_view(Sun.xy, 1.0));
    float toSun = Sun.z > 0.5 ? pow(max(dot(dir, sunDir), 0.0), 6.0) * World.x : 0.0;
    vec3 tint = mix(FogTint.rgb, FogTint.rgb * vec3(1.25, 1.05, 0.8) + vec3(0.08, 0.04, 0.0), toSun);
    c = mix(c, tint, clamp(haze, 0.0, 0.7));
    fragColor = vec4(c, 1.0);
}

#version 330
// Smooths the ambient occlusion without bleeding over edges.
#moj_import <mikraze:fx.glsl>

uniform sampler2D InSampler;
uniform sampler2D DepthSampler;

in vec2 texCoord;
out vec4 fragColor;

void main() {
    vec2 texel = 1.0 / vec2(textureSize(InSampler, 0));
#ifdef HORIZONTAL
    vec2 dir = vec2(texel.x, 0.0);
#else
    vec2 dir = vec2(0.0, texel.y);
#endif
    float z0 = fx_view(texCoord, texture(DepthSampler, texCoord).r).z;
    float sum = 0.0, wsum = 0.0;
    for (int i = -3; i <= 3; i++) {
        vec2 uv = texCoord + dir * float(i);
        float z = fx_view(uv, texture(DepthSampler, uv).r).z;
        float w = exp(-float(i * i) / 8.0) * exp(-abs(z - z0) / max(0.03 * abs(z0), 0.05));
        sum += texture(InSampler, uv).r * w;
        wsum += w;
    }
    float ao = sum / max(wsum, 1e-4);
    fragColor = vec4(ao, ao, ao, 1.0);
}

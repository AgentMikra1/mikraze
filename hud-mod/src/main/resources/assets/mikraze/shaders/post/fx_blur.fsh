#version 330
// A soft blur in one direction (run twice: across, then down).
uniform sampler2D InSampler;

in vec2 texCoord;
out vec4 fragColor;

float fx_noise(vec2 px) { return fract(52.9829189 * fract(dot(px, vec2(0.06711056, 0.00583715)))); }

void main() {
    vec2 texel = 1.0 / vec2(textureSize(InSampler, 0));
#ifdef HORIZONTAL
    vec2 dir = vec2(texel.x, 0.0);
#else
    vec2 dir = vec2(0.0, texel.y);
#endif
    // 9 taps folded into 5 bilinear samples
    vec3 c = texture(InSampler, texCoord).rgb * 0.227027;
    c += texture(InSampler, texCoord + dir * 1.3846153).rgb * 0.3162162;
    c += texture(InSampler, texCoord - dir * 1.3846153).rgb * 0.3162162;
    c += texture(InSampler, texCoord + dir * 3.2307692).rgb * 0.0702702;
    c += texture(InSampler, texCoord - dir * 3.2307692).rgb * 0.0702702;
    fragColor = vec4(c + (fx_noise(gl_FragCoord.xy) - 0.5) / 255.0, 1.0);
}

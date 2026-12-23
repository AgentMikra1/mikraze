#version 330
// Bloom: keeps the bright parts of the picture (lights, sun, lava), smaller.
#moj_import <mikraze:fx.glsl>

uniform sampler2D InSampler;

in vec2 texCoord;
out vec4 fragColor;

void main() {
    vec2 t = 1.0 / vec2(textureSize(InSampler, 0));
    // 4 taps: a soft 2x2 average while shrinking.
    vec3 c = (texture(InSampler, texCoord + t * vec2(-0.5, -0.5)).rgb + texture(InSampler, texCoord + t * vec2(0.5, -0.5)).rgb
            + texture(InSampler, texCoord + t * vec2(-0.5, 0.5)).rgb + texture(InSampler, texCoord + t * vec2(0.5, 0.5)).rgb) * 0.25;
    float l = fx_luma(c);
    float knee = 0.18;
    float th = 0.8;
    float soft = clamp(l - th + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 1e-4);
    float w = max(soft, l - th) / max(l, 1e-4);
    // a little of everything too, for a soft dreamy glow
    vec3 b = c * clamp(w, 0.0, 1.0) + c * 0.03;
    // stored as sqrt (more precision for faint glow in 8 bits), with dither
    fragColor = vec4(sqrt(b) + (fx_noise(gl_FragCoord.xy) - 0.5) / 255.0, 1.0);
}

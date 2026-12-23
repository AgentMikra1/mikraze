#version 330
// Halves the size, smoothly.
uniform sampler2D InSampler;

in vec2 texCoord;
out vec4 fragColor;

float fx_noise(vec2 px) { return fract(52.9829189 * fract(dot(px, vec2(0.06711056, 0.00583715)))); }

void main() {
    vec2 t = 1.0 / vec2(textureSize(InSampler, 0));
    vec3 c = texture(InSampler, texCoord).rgb * 0.5
           + (texture(InSampler, texCoord + t * vec2(-1.0, -1.0)).rgb + texture(InSampler, texCoord + t * vec2(1.0, -1.0)).rgb
            + texture(InSampler, texCoord + t * vec2(-1.0, 1.0)).rgb + texture(InSampler, texCoord + t * vec2(1.0, 1.0)).rgb) * 0.125;
    fragColor = vec4(c + (fx_noise(gl_FragCoord.xy) - 0.5) / 255.0, 1.0);
}

// Mikraze Shaders: values shared by every pass (filled each frame by MikrazeShaders.java).
layout(std140) uniform MikrazeFx {
    mat4 ProjMat;       // the world's projection
    mat4 ProjInv;       // and its inverse (screen + depth -> position)
    vec4 Screen;        // width, height, 1/width, 1/height
    vec4 Sun;           // xy: sun on screen (0..1), z: sun in front of you (0/1), w: how high the sun is (-1..1)
    vec4 FogTint;       // rgb: the game's fog colour, a: render distance in blocks
    vec4 Strength;      // ambient occlusion, haze, sun rays, bloom
    vec4 Look;          // sharpen, vignette, exposure, saturation
    vec4 Grade;         // contrast, warmth, teal/orange split, time in seconds
    vec4 World;         // day (0..1), underwater, rain, sky light (0/1)
};

float fx_luma(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }

// Depth (0..1) to a position in front of the camera (in blocks).
vec3 fx_view(vec2 uv, float depth) {
    vec4 p = ProjInv * vec4(uv * 2.0 - 1.0, depth * 2.0 - 1.0, 1.0);
    return p.xyz / p.w;
}

// A position in front of the camera back to the screen (xy) and depth (z).
vec3 fx_screen(vec3 view) {
    vec4 c = ProjMat * vec4(view, 1.0);
    return c.xyz / c.w * 0.5 + 0.5;
}

bool fx_sky(float depth) { return depth >= 0.99999; }

// Small per-pixel noise that hides banding.
float fx_noise(vec2 px) { return fract(52.9829189 * fract(dot(px, vec2(0.06711056, 0.00583715)))); }

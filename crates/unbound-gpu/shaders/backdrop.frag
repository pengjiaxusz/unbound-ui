#version 460

// ---------------------------------------------------------------------------
// 应用内亚克力（In-App Acrylic）与背景虚化合成（ADR-0067）。
//
// 采样全分辨率模糊背景，在单 Pass 内依次完成：
// 1. 圆角矩形 SDF 抗锯齿遮罩；
// 2. 可选色彩饱和度微调（Vibrancy）；
// 3. Fluent 2 / WinUI 3 明度混合（Luminosity Blend）——保留下层色彩色相，
//    将明度收敛至目标色调可读区间；
// 4. 色调叠层（Tint Overlay）；
// 5. 屏幕空间 Interleaved Gradient Noise 微噪点，消除深色渐变色带。
//
// 当 tint_color.a、params.x、params.y 均为 0 且 params.z <= 0 时，严格退化为
// 原始模糊纹理输出，保持与历史纯模糊调用的像素级兼容。
// ---------------------------------------------------------------------------

layout(set = 0, binding = 0) uniform sampler2D u_blurred;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 out_color;

layout(push_constant) uniform BackdropCompositePush {
    // 物理像素矩形：(x, y, width, height)。
    vec4 rect;
    // 圆角半径：左上、右上、右下、左下。
    vec4 radii;
    // 亚克力色调叠层：rgb 为归一化 sRGB 色值，a 为 tint_opacity。
    vec4 tint_color;
    // 物理材质参数：x = luminosity_opacity，y = noise_opacity，z = saturation，w = 保留。
    vec4 params;
} pc;

float sd_rounded_box(vec2 p, vec2 half_size, vec4 radii) {
    float r = (p.x < 0.0)
        ? ((p.y < 0.0) ? radii.x : radii.w)
        : ((p.y < 0.0) ? radii.y : radii.z);
    r = clamp(r, 0.0, min(half_size.x, half_size.y));
    vec2 q = abs(p) - half_size + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

vec3 linear_to_srgb(vec3 c) {
    vec3 lo = c * 12.92;
    vec3 hi = 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055;
    return mix(lo, hi, step(vec3(0.0031308), c));
}

vec3 srgb_to_linear(vec3 c) {
    vec3 lo = c / 12.92;
    vec3 hi = pow(max((c + 0.055) / 1.055, vec3(0.0)), vec3(2.4));
    return mix(lo, hi, step(vec3(0.04045), c));
}

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

// W3C Compositing / WinUI 3 标准 Luminosity 混合：保留色相与饱和度，替换明度。
vec3 clip_color(vec3 c) {
    float l = luma(c);
    float n = min(min(c.r, c.g), c.b);
    float x = max(max(c.r, c.g), c.b);
    if (n < 0.0) {
        c = l + (((c - l) * l) / max(l - n, 1e-5));
    }
    if (x > 1.0) {
        c = l + (((c - l) * (1.0 - l)) / max(x - l, 1e-5));
    }
    return clamp(c, 0.0, 1.0);
}

vec3 set_lum(vec3 c, float target_l) {
    float d = target_l - luma(c);
    return clip_color(c + vec3(d));
}

float interleaved_gradient_noise(vec2 pixel) {
    return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

void main() {
    vec2 size = vec2(textureSize(u_blurred, 0));
    vec2 center = pc.rect.xy + pc.rect.zw * 0.5;
    float sd = sd_rounded_box(gl_FragCoord.xy - center, pc.rect.zw * 0.5, pc.radii);
    float alpha = clamp(0.5 - sd, 0.0, 1.0);
    if (alpha <= 0.0) {
        discard;
    }

    vec4 texel = texture(u_blurred, gl_FragCoord.xy / size);

    float tint_op = clamp(pc.tint_color.a, 0.0, 1.0);
    float lum_op = clamp(pc.params.x, 0.0, 1.0);
    float noise_op = clamp(pc.params.y, 0.0, 0.25);
    float sat = pc.params.z;

    if (tint_op <= 0.0 && lum_op <= 0.0 && noise_op <= 0.0 && sat <= 0.0) {
        out_color = vec4(texel.rgb, texel.a * alpha);
        return;
    }

    vec3 bg_srgb = linear_to_srgb(clamp(texel.rgb, 0.0, 1.0));
    if (sat > 0.0) {
        float bg_l = luma(bg_srgb);
        bg_srgb = clamp(mix(vec3(bg_l), bg_srgb, sat), 0.0, 1.0);
    }

    vec3 tint_srgb = clamp(pc.tint_color.rgb, 0.0, 1.0);
    vec3 after_lum = (lum_op > 0.0)
        ? mix(bg_srgb, set_lum(bg_srgb, luma(tint_srgb)), lum_op)
        : bg_srgb;
    vec3 after_tint = (tint_op > 0.0)
        ? mix(after_lum, tint_srgb, tint_op)
        : after_lum;

    vec3 final_srgb = after_tint;
    if (noise_op > 0.0) {
        float ign = interleaved_gradient_noise(floor(gl_FragCoord.xy));
        final_srgb = clamp(final_srgb + vec3((ign - 0.5) * 2.0 * noise_op), 0.0, 1.0);
    }

    out_color = vec4(srgb_to_linear(final_srgb), alpha);
}

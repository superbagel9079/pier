// Pier: egui's fragment shader with a second output, the coverage each colour channel blends by
// (dst = src + dst * (1 - mask)). Appended to egui.wgsl when the device has dual-source blending.

struct DualOutput {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) mask: vec4<f32>,
};

/// DirectWrite's default enhanced contrast (eased off to none for light text, below), and the gamma ratios of gamma
/// 1.8 (`DWrite_GetGammaRatios` in Windows Terminal's dwrite_helpers.cpp). Measured against DirectWrite's own pixels
/// (`dwrite::tests::as_on_screen`), Pier's grey text is within 1.3/255 of them; a contrast of 1 for all text drew it
/// 15 % heavier, and did not make small grey text any sharper (its letters ran into each other: the layout's
/// advances, since fixed in epaint, see `text::SystemAdvances`).
const CLEARTYPE_CONTRAST: f32 = 0.5;
const CLEARTYPE_GAMMA_RATIOS: vec4<f32> = vec4<f32>(0.148054421, -0.894594550, 1.47590804, -0.324668258);

fn dual(in: VertexOutput) -> DualOutput {
    let tex = sample_texture(in);
    var out: DualOutput;
    if tex.a == 0.0 && 0.0 < max(tex.r, max(tex.g, tex.b)) {
        // A sub-pixel glyph: (r, g, b) is how much of each sub-pixel the glyph covers, as DirectWrite drew it.
        // Blended as DirectWrite blends ClearType, on gamma values (Microsoft's own copy of it: Windows Terminal,
        // src/renderer/atlas/dwrite_helpers.hlsl, MIT): its enhanced contrast, less the lighter the text
        // (`DWrite_ApplyLightOnDarkContrastAdjustment`), then its alpha correction for gamma 1.8 by the text's colour.
        let straight = in.color.rgb / max(in.color.a, 1e-4);
        let k = CLEARTYPE_CONTRAST * saturate(4.0 * (0.75 - dot(straight, vec3<f32>(0.25, 0.5, 0.25))));
        let contrasted = tex.rgb * (k + 1.0) / (tex.rgb * k + 1.0);
        let g = CLEARTYPE_GAMMA_RATIOS;
        let a = contrasted;
        let cover = saturate(a + a * (1.0 - a) * ((g.x * straight + g.y) * a + (g.z * straight + g.w)));
        let weights = cover * in.color.a;
        out.color = vec4<f32>(weights * straight, max(weights.r, max(weights.g, weights.b)));
        out.mask = vec4<f32>(weights, out.color.a);
    } else {
        out.color = in.color * tex;
        out.mask = vec4<f32>(out.color.a);
    }
    if r_locals.dithering == 1 {
        out.color = vec4<f32>(dither_interleaved(out.color.rgb, 256.0, in.position), out.color.a);
    }
    return out;
}

@fragment
fn fs_dual_gamma_framebuffer(in: VertexOutput) -> DualOutput {
    return dual(in);
}

@fragment
fn fs_dual_linear_framebuffer(in: VertexOutput) -> DualOutput {
    var out = dual(in);
    out.color = vec4<f32>(linear_from_gamma_rgb(out.color.rgb), out.color.a);
    return out;
}

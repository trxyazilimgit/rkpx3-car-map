//! Gunduz/gece renkleri ve yakinliga gore yol kalinliklari.
pub type Rgb = u32;
pub struct Theme { pub land: Rgb, pub fills: [Rgb; 9], pub lines: [Rgb; 16], pub casing: [Rgb; 16], pub text: Rgb, pub water_text: Rgb, pub halo: Rgb, pub street: Rgb }

pub static DAY: Theme = Theme {
    land: 0xF4F2ED,
    //     konut     sanayi    okul/hst  cimen     orman     kum       havaalani su        bina
    fills: [0xECE9E2, 0xE9E7EE, 0xF1EBDC, 0xD2EBCB, 0xC3E3BC, 0xF8EDCB, 0xE4E7F0, 0x9FD0F1, 0xE0DBD0],
    //     dere      nehir     il siniri ulke      ray       pist      patika    toprak    servis    sokak     3.derece  2.derece  il yolu   baglanti  dvl.yolu  otoyol
    lines: [0x9FD0F1, 0x9FD0F1, 0xB9B0C9, 0x8E82A8, 0xB4B2B0, 0xC8CDDB, 0xD9CDB8, 0xDCCFB6, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF, 0xFFF6D8, 0xFFE39A, 0xFFCF70, 0xFFC45C, 0xF79A45],
    casing: [0, 0, 0, 0, 0, 0, 0, 0, 0xD8D4CB, 0xD3CEC4, 0xC8C2B5, 0xD9C58C, 0xDDB455, 0xD99F3A, 0xD6952B, 0xCB6F1E],
    text: 0x2B3440, water_text: 0x3B7FB0, halo: 0xFFFFFF, street: 0x4A5361,
};
pub static NIGHT: Theme = Theme {
    land: 0x161D27,
    fills: [0x1B2430, 0x1E2633, 0x22293A, 0x1A2D2B, 0x192B28, 0x2B2A25, 0x222A38, 0x0F304B, 0x263141],
    lines: [0x12395A, 0x12395A, 0x4B4668, 0x776CA0, 0x3E4654, 0x343E4F, 0x35404F, 0x35404F, 0x323D4D, 0x3A4759, 0x46546A, 0x5A6170, 0x86714A, 0xA17A3D, 0xB38238, 0xD98533],
    casing: [0, 0, 0, 0, 0, 0, 0, 0, 0x10161E, 0x10161E, 0x10161E, 0x10161E, 0x10161E, 0x10161E, 0x10161E, 0x10161E],
    text: 0xE6ECF5, water_text: 0x6FAFDC, halo: 0x10161E, street: 0xB4C0D0,
};

/// Yogunluk 1 icin piksel genisligi: z6, z10, z14, z18.
const WIDTHS: [[f32; 4]; 16] = [
    [0.0, 0.2, 0.9, 5.0], [0.3, 0.8, 2.6, 14.0], [0.7, 1.0, 1.4, 2.0], [1.4, 1.8, 2.6, 4.0], [0.2, 0.5, 1.3, 3.5], [0.3, 1.2, 9.0, 70.0],
    [0.0, 0.0, 0.5, 4.0], [0.0, 0.0, 0.7, 5.0], [0.0, 0.0, 1.2, 10.0], [0.0, 0.2, 2.4, 17.0], [0.0, 0.7, 4.0, 20.0], [0.2, 1.1, 5.0, 23.0],
    [0.6, 1.7, 6.0, 26.0], [0.3, 0.9, 4.2, 17.0], [1.1, 2.2, 7.0, 28.0], [1.5, 2.8, 8.0, 31.0],
];
pub fn width(class: u8, z: f32) -> f32 {
    let w = &WIDTHS[class as usize & 15];
    let t = ((z - 6.0) / 4.0).clamp(0.0, 3.0);
    let i = (t as usize).min(2);
    let f = t - i as f32;
    let (a, b) = (w[i], w[i + 1]);
    if a <= 0.0 { b * f } else { a * (b / a).powf(f) }
}

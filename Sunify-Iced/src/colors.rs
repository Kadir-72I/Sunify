use iced::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AmbientPalette {
    pub primary: Color,
    pub secondary: Color,
}

impl Default for AmbientPalette {
    fn default() -> Self {
        Self {
            primary: Color::from_rgb8(37, 99, 235),
            secondary: Color::from_rgb8(109, 40, 217),
        }
    }
}

impl AmbientPalette {
    pub fn lerp(self, target: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            primary: lerp_color(self.primary, target.primary, k),
            secondary: lerp_color(self.secondary, target.secondary, k),
        }
    }

    pub fn close_to(self, other: Self) -> bool {
        (self.primary.r - other.primary.r).abs() < 0.006
            && (self.primary.g - other.primary.g).abs() < 0.006
            && (self.primary.b - other.primary.b).abs() < 0.006
            && (self.secondary.r - other.secondary.r).abs() < 0.006
            && (self.secondary.g - other.secondary.g).abs() < 0.006
            && (self.secondary.b - other.secondary.b).abs() < 0.006
    }

    /// Mix a dark glass base with a percentage of the active cover's dominant color
    pub fn tinted_glass(self, base_r: f32, base_g: f32, base_b: f32, mix: f32, alpha: f32) -> Color {
        let k = mix.clamp(0.0, 0.45);
        Color::from_rgba(
            base_r * (1.0 - k) + self.primary.r * k,
            base_g * (1.0 - k) + self.primary.g * k,
            base_b * (1.0 - k) + self.primary.b * k,
            alpha,
        )
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let rf = r / 255.0;
    let gf = g / 255.0;
    let bf = b / 255.0;
    let max_c = rf.max(gf).max(bf);
    let min_c = rf.min(gf).min(bf);
    let delta = max_c - min_c;
    let h = if delta < 1e-6 {
        0.0
    } else if (max_c - rf).abs() < 1e-6 {
        60.0 * (((gf - bf) / delta).rem_euclid(6.0))
    } else if (max_c - gf).abs() < 1e-6 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let s = if max_c > 1e-6 { delta / max_c } else { 0.0 };
    (h, s, max_c)
}

/// Accurate dominant-hue histogram palette extractor.
/// Groups pixels into 12 hue buckets weighted by saturation^2 * vibrancy so opposite
/// colors never average into muddy brown/grey, producing true cover-matched colors.
pub fn extract_palette_from_rgba(rgba: &[u8]) -> AmbientPalette {
    let mut bucket_w = [0.0f64; 12];
    let mut bucket_r = [0.0f64; 12];
    let mut bucket_g = [0.0f64; 12];
    let mut bucket_b = [0.0f64; 12];

    let mut neutral_r = 0.0f64;
    let mut neutral_g = 0.0f64;
    let mut neutral_b = 0.0f64;
    let mut neutral_w = 0.0f64;

    // Sample ~512 evenly distributed pixels
    let step = (rgba.len() / (4 * 512)).max(1) * 4;
    let mut i = 0usize;
    while i + 3 < rgba.len() {
        let r = rgba[i] as f64;
        let g = rgba[i + 1] as f64;
        let b = rgba[i + 2] as f64;
        i += step;

        let (h, s, v) = rgb_to_hsv(r, g, b);
        if v < 0.14 || (v > 0.95 && s < 0.12) {
            continue;
        }
        if s >= 0.18 {
            let idx = ((h / 30.0).floor() as usize).min(11);
            // Weight strongly by saturation & mid-high brightness so vivid cover tones win
            let bright_w = 1.0 - (v - 0.62).abs();
            let w = (s * s * 4.5 + 0.15) * bright_w.max(0.25);
            bucket_w[idx] += w;
            bucket_r[idx] += r * w;
            bucket_g[idx] += g * w;
            bucket_b[idx] += b * w;
        } else {
            neutral_r += r;
            neutral_g += g;
            neutral_b += b;
            neutral_w += 1.0;
        }
    }

    // Find primary dominant hue bucket
    let mut best1: Option<usize> = None;
    for idx in 0..12 {
        if bucket_w[idx] > 0.1 && best1.map(|b| bucket_w[idx] > bucket_w[b]).unwrap_or(true) {
            best1 = Some(idx);
        }
    }

    let Some(b1) = best1 else {
        // Monochrome / B&W cover: clean cool slate tint derived from average luminance
        let avg = if neutral_w > 0.0 {
            ((neutral_r + neutral_g + neutral_b) / (3.0 * neutral_w)).clamp(65.0, 155.0) as u8
        } else {
            95
        };
        return AmbientPalette {
            primary: Color::from_rgb8(avg, avg.saturating_add(4), avg.saturating_add(14)),
            secondary: Color::from_rgb8(
                avg.saturating_sub(18),
                avg.saturating_sub(12),
                avg.saturating_add(4),
            ),
        };
    };

    let pr = (bucket_r[b1] / bucket_w[b1]).round().clamp(24.0, 240.0) as u8;
    let pg = (bucket_g[b1] / bucket_w[b1]).round().clamp(24.0, 240.0) as u8;
    let pb = (bucket_b[b1] / bucket_w[b1]).round().clamp(24.0, 240.0) as u8;

    // Find secondary hue bucket at least 2 buckets away for rich gradient harmony
    let mut best2: Option<usize> = None;
    for idx in 0..12 {
        let dist = ((idx as isize - b1 as isize).abs()).min(12 - (idx as isize - b1 as isize).abs());
        if dist >= 2
            && bucket_w[idx] > bucket_w[b1] * 0.18
            && best2.map(|b| bucket_w[idx] > bucket_w[b]).unwrap_or(true)
        {
            best2 = Some(idx);
        }
    }

    let (sr, sg, sb) = if let Some(b2) = best2 {
        (
            (bucket_r[b2] / bucket_w[b2]).round().clamp(24.0, 240.0) as u8,
            (bucket_g[b2] / bucket_w[b2]).round().clamp(24.0, 240.0) as u8,
            (bucket_b[b2] / bucket_w[b2]).round().clamp(24.0, 240.0) as u8,
        )
    } else {
        // Harmonious deeper analogous shade of primary
        (
            ((pr as f32 * 0.72) as u8).max(20),
            ((pg as f32 * 0.72) as u8).max(20),
            ((pb as f32 * 0.85) as u8).max(24),
        )
    };

    AmbientPalette {
        primary: Color::from_rgb8(pr, pg, pb),
        secondary: Color::from_rgb8(sr, sg, sb),
    }
}

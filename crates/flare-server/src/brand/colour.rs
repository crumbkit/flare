//! The accent's colour maths: an sRGB colour to OKLCH and back, the WCAG
//! contrast ratio of two colours, which the tests use, and the six accent
//! tokens that a brand colour gives.
//!
//! A brand colour keeps its hue and at most its own chroma. Each token
//! takes the lightness of flare's own token in that theme, and at most
//! that token's chroma, so links, buttons and focus rings keep the
//! contrast flare's own blue has. When a token's colour falls outside
//! sRGB, its chroma is lowered until it fits, which keeps the lightness
//! and the hue exact.
//!
//! The conversions are Björn Ottosson's OKLab matrices, written out here
//! because the server needs only these few functions. A colour crate
//! replaces them if flare ever needs another colour space or gamut.

/// A colour in OKLCH: lightness from 0 to 1, chroma, and hue in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Oklch {
    /// Lightness, from 0 to 1.
    pub(crate) l: f64,
    /// Chroma, from 0.
    pub(crate) c: f64,
    /// Hue in degrees, from 0 to 360.
    pub(crate) h: f64,
}

/// One theme's three accent tokens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Theme {
    /// `--accent`: links, buttons and focus rings.
    pub(crate) accent: Oklch,
    /// `--accent-tint`: the background of a chosen item.
    pub(crate) tint: Oklch,
    /// `--accent-ink`: text on the tint.
    pub(crate) ink: Oklch,
}

/// The accent tokens of both themes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tokens {
    /// The light theme's.
    pub(crate) light: Theme,
    /// The dark theme's.
    pub(crate) dark: Theme,
}

/// flare's own accent tokens as (lightness, chroma), in the order accent,
/// tint, ink: the light theme's, then the dark theme's.
const LIGHT: [(f64, f64); 3] = [(0.46, 0.15), (0.92, 0.04), (0.30, 0.10)];
const DARK: [(f64, f64); 3] = [(0.72, 0.12), (0.32, 0.06), (0.86, 0.07)];

/// sRGB's transfer function, from an 8-bit channel to linear light.
fn linear(channel: u8) -> f64 {
    let value = f64::from(channel) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// The inverse of [`linear`], from linear light to an 8-bit channel,
/// clipped to the range.
#[cfg(test)]
fn encoded(value: f64) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let gamma = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    let scaled = (gamma * 255.0).round().clamp(0.0, 255.0);
    // The value is clamped to 0..=255 and rounded, so it fits a u8.
    (0..=u8::MAX)
        .find(|step| f64::from(*step) >= scaled)
        .unwrap_or(u8::MAX)
}

impl Oklch {
    /// The OKLCH colour of the sRGB colour `#rrggbb`.
    pub(crate) fn from_hex(r: u8, g: u8, b: u8) -> Self {
        let (r, g, b) = (linear(r), linear(g), linear(b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        let lightness = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
        let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
        let bb = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
        let chroma = a.hypot(bb);
        let hue = if chroma < 1e-6 {
            0.0
        } else {
            bb.atan2(a).to_degrees().rem_euclid(360.0)
        };
        Self {
            l: lightness,
            c: chroma,
            h: hue,
        }
    }

    /// The colour in linear sRGB, which may fall outside 0 to 1.
    fn to_linear(self) -> (f64, f64, f64) {
        let (a, b) = (
            self.c * self.h.to_radians().cos(),
            self.c * self.h.to_radians().sin(),
        );
        let l = (self.l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m = (self.l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s = (self.l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        (
            4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
            -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
            -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
        )
    }

    /// Whether the colour lies inside sRGB.
    pub(crate) fn in_srgb(self) -> bool {
        let (r, g, b) = self.to_linear();
        [r, g, b]
            .iter()
            .all(|channel| (-1e-6..=1.0 + 1e-6).contains(channel))
    }

    /// The nearest 8-bit sRGB colour, clipped to sRGB.
    #[cfg(test)]
    pub(crate) fn to_srgb_bytes(self) -> (u8, u8, u8) {
        let (r, g, b) = self.to_linear();
        (encoded(r), encoded(g), encoded(b))
    }

    /// The colour's relative luminance, clipped to sRGB, as WCAG measures it.
    #[cfg(test)]
    fn luminance(self) -> f64 {
        let (r, g, b) = self.to_linear();
        0.2126 * r.clamp(0.0, 1.0) + 0.7152 * g.clamp(0.0, 1.0) + 0.0722 * b.clamp(0.0, 1.0)
    }

    /// The colour as CSS, such as `oklch(46% 0.091 170)`.
    pub(crate) fn css(self) -> String {
        format!(
            "oklch({}% {:.3} {})",
            (self.l * 100.0).round(),
            self.c,
            self.h.round()
        )
    }
}

/// The WCAG contrast ratio of two colours, from 1 to 21. The tests check
/// the derived tokens with it.
#[cfg(test)]
pub(crate) fn contrast(one: Oklch, other: Oklch) -> f64 {
    let (a, b) = (one.luminance(), other.luminance());
    let (light, dark) = if a > b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

/// The token at lightness `l` with the brand's hue and at most `most`
/// chroma, lowered until it lies inside sRGB. The chroma is cut to three
/// decimals, as [`Oklch::css`] writes it, and the hue rounded to a degree.
fn token(brand: Oklch, (l, most): (f64, f64)) -> Oklch {
    let h = brand.h.round();
    let fits = |c: f64| Oklch { l, c, h }.in_srgb();
    let mut c = brand.c.min(most);
    if !fits(c) {
        let (mut low, mut high) = (0.0, c);
        for _ in 0..32 {
            let middle = f64::midpoint(low, high);
            if fits(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        c = low;
    }
    Oklch {
        l,
        c: (c * 1000.0).floor() / 1000.0,
        h,
    }
}

/// One theme's tokens from flare's own `levels`.
fn theme(brand: Oklch, [accent, tint, ink]: [(f64, f64); 3]) -> Theme {
    Theme {
        accent: token(brand, accent),
        tint: token(brand, tint),
        ink: token(brand, ink),
    }
}

/// The six accent tokens of a brand colour.
pub(crate) fn tokens(brand: Oklch) -> Tokens {
    Tokens {
        light: theme(brand, LIGHT),
        dark: theme(brand, DARK),
    }
}

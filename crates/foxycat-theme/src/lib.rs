//! Theme tokens and the built-in default theme for FoxyCat.
//!
//! Implements the theme-token parts of `SPEC-COMMON-001` (FR-COMMON-004 to
//! FR-COMMON-007). The final theme system is deferred; components consume a
//! [`Theme`] value as data so themes can later be swapped without changing
//! component APIs.
//!
//! The built-in default theme is a dark base with fluorescent orange as
//! [`Colors::primary`] and fluorescent blue as [`Colors::secondary`].

use std::fmt;

use serde::{Deserialize, Serialize};

/// sRGB color with 8-bit channels and straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` (case-insensitive, leading `#` required).
    pub fn from_hex(text: &str) -> Result<Self, ColorParseError> {
        let hex = text
            .strip_prefix('#')
            .ok_or_else(|| ColorParseError::new("color must start with '#'"))?;
        if hex.len() != 6 && hex.len() != 8 {
            return Err(ColorParseError::new("color must be #RRGGBB or #RRGGBBAA"));
        }
        if !hex.is_ascii() {
            return Err(ColorParseError::new("color contains non-ASCII characters"));
        }
        let parse = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&hex[range], 16)
                .map_err(|_| ColorParseError::new("color contains non-hex digits"))
        };
        let r = parse(0..2)?;
        let g = parse(2..4)?;
        let b = parse(4..6)?;
        let a = if hex.len() == 8 { parse(6..8)? } else { 255 };
        Ok(Self { r, g, b, a })
    }

    /// Formats as `#RRGGBB` when opaque, otherwise `#RRGGBBAA`.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    /// sRGB channels in `0.0..=1.0` as `(r, g, b, a)`.
    pub fn channels_f64(self) -> (f64, f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
            f64::from(self.a) / 255.0,
        )
    }

    /// WCAG 2.x relative luminance (alpha ignored; intended for opaque colors).
    pub fn relative_luminance(self) -> f64 {
        fn linearize(channel: u8) -> f64 {
            let c = f64::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// WCAG contrast ratio between two opaque colors (1.0..=21.0).
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
    }
}

/// Error returned by [`Color::from_hex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorParseError {
    message: &'static str,
}

impl ColorParseError {
    const fn new(message: &'static str) -> Self {
        Self { message }
    }
}

impl fmt::Display for ColorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for ColorParseError {}

/// Semantic color roles for the default theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub background: Color,
    pub surface: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub secondary: Color,
    pub on_secondary: Color,
    pub text: Color,
    pub text_muted: Color,
    pub border: Color,
    pub focus_ring: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
    pub scrim: Color,
}

/// Corner radii in logical pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub small: f32,
    pub medium: f32,
    pub large: f32,
    pub pill: f32,
}

/// Spacing scale in logical pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    pub xs: f32,
    pub small: f32,
    pub medium: f32,
    pub large: f32,
    pub xl: f32,
}

/// Typography tokens (logical pixel sizes, numeric font weights).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    pub font_family_ui: String,
    pub font_family_mono: String,
    pub font_size_small: f32,
    pub font_size_body: f32,
    pub font_size_large: f32,
    pub font_size_title: f32,
    pub font_weight_regular: u16,
    pub font_weight_medium: u16,
    pub font_weight_bold: u16,
    pub line_height_body: f32,
}

/// Semantic icon identifier resolved to a bundled symbolic icon asset.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IconRef(String);

impl IconRef {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Semantic icon tokens used by FoxyCat UI (FR-COMMON-004, FR-COMMON-022).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconTokens {
    pub power: IconRef,
    pub reboot: IconRef,
    pub suspend: IconRef,
    pub search: IconRef,
    pub launcher: IconRef,
    pub terminal: IconRef,
    pub files: IconRef,
    pub settings: IconRef,
    pub network: IconRef,
    pub volume: IconRef,
    pub volume_muted: IconRef,
    pub bluetooth: IconRef,
    pub battery: IconRef,
    pub lock: IconRef,
    pub logout: IconRef,
    pub close: IconRef,
    pub minimize: IconRef,
    pub maximize: IconRef,
    pub pin: IconRef,
}

impl IconTokens {
    /// All icon tokens as `(token name, icon reference)` pairs.
    pub fn all(&self) -> [(&'static str, &IconRef); 19] {
        [
            ("power", &self.power),
            ("reboot", &self.reboot),
            ("suspend", &self.suspend),
            ("search", &self.search),
            ("launcher", &self.launcher),
            ("terminal", &self.terminal),
            ("files", &self.files),
            ("settings", &self.settings),
            ("network", &self.network),
            ("volume", &self.volume),
            ("volume_muted", &self.volume_muted),
            ("bluetooth", &self.bluetooth),
            ("battery", &self.battery),
            ("lock", &self.lock),
            ("logout", &self.logout),
            ("close", &self.close),
            ("minimize", &self.minimize),
            ("maximize", &self.maximize),
            ("pin", &self.pin),
        ]
    }
}

/// The complete FoxyCat theme token set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub colors: Colors,
    pub radii: Radii,
    pub spacing: Spacing,
    pub typography: Typography,
    pub icons: IconTokens,
}

/// Metadata and encoded PNG bytes for one bundled FoxyCat symbolic icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundledIcon {
    /// Semantic icon token name (for example `"close"`).
    pub token: &'static str,
    /// Encoded PNG image bytes (24x24, white glyph with alpha).
    pub png: &'static [u8],
}

/// The bundled FoxyCat symbolic icon set (FR-COMMON-022).
///
/// Assets live in `crates/foxycat-theme/assets/icons` and are compiled into
/// the crate so consumers never depend on an installed icon theme.
pub const BUNDLED_ICONS: [BundledIcon; 19] = [
    BundledIcon {
        token: "power",
        png: include_bytes!("../assets/icons/power.png"),
    },
    BundledIcon {
        token: "reboot",
        png: include_bytes!("../assets/icons/reboot.png"),
    },
    BundledIcon {
        token: "suspend",
        png: include_bytes!("../assets/icons/suspend.png"),
    },
    BundledIcon {
        token: "search",
        png: include_bytes!("../assets/icons/search.png"),
    },
    BundledIcon {
        token: "launcher",
        png: include_bytes!("../assets/icons/launcher.png"),
    },
    BundledIcon {
        token: "terminal",
        png: include_bytes!("../assets/icons/terminal.png"),
    },
    BundledIcon {
        token: "files",
        png: include_bytes!("../assets/icons/files.png"),
    },
    BundledIcon {
        token: "settings",
        png: include_bytes!("../assets/icons/settings.png"),
    },
    BundledIcon {
        token: "network",
        png: include_bytes!("../assets/icons/network.png"),
    },
    BundledIcon {
        token: "volume",
        png: include_bytes!("../assets/icons/volume.png"),
    },
    BundledIcon {
        token: "volume_muted",
        png: include_bytes!("../assets/icons/volume_muted.png"),
    },
    BundledIcon {
        token: "bluetooth",
        png: include_bytes!("../assets/icons/bluetooth.png"),
    },
    BundledIcon {
        token: "battery",
        png: include_bytes!("../assets/icons/battery.png"),
    },
    BundledIcon {
        token: "lock",
        png: include_bytes!("../assets/icons/lock.png"),
    },
    BundledIcon {
        token: "logout",
        png: include_bytes!("../assets/icons/logout.png"),
    },
    BundledIcon {
        token: "close",
        png: include_bytes!("../assets/icons/close.png"),
    },
    BundledIcon {
        token: "minimize",
        png: include_bytes!("../assets/icons/minimize.png"),
    },
    BundledIcon {
        token: "maximize",
        png: include_bytes!("../assets/icons/maximize.png"),
    },
    BundledIcon {
        token: "pin",
        png: include_bytes!("../assets/icons/pin.png"),
    },
];

/// Higher-resolution (96x96) variants of bundled icons rendered at large
/// sizes (dock/desktop icons) so upscaling from the 24x24 symbolic set does
/// not blur.
pub const BUNDLED_LARGE_ICONS: [BundledIcon; 4] = [
    BundledIcon {
        token: "launcher",
        png: include_bytes!("../assets/icons/large/launcher.png"),
    },
    BundledIcon {
        token: "terminal",
        png: include_bytes!("../assets/icons/large/terminal.png"),
    },
    BundledIcon {
        token: "files",
        png: include_bytes!("../assets/icons/large/files.png"),
    },
    BundledIcon {
        token: "settings",
        png: include_bytes!("../assets/icons/large/settings.png"),
    },
];

/// Resolves a semantic icon name (like `"close"`) to its bundled asset.
pub fn bundled_icon(token: &str) -> Option<&'static BundledIcon> {
    BUNDLED_ICONS.iter().find(|icon| icon.token == token)
}

/// Resolves a semantic icon name to its 96x96 bundled variant when available.
pub fn bundled_large_icon(token: &str) -> Option<&'static BundledIcon> {
    BUNDLED_LARGE_ICONS.iter().find(|icon| icon.token == token)
}

/// Resolves an [`IconRef`] token to its 96x96 bundled variant.
pub fn bundled_large_icon_for(icon: &IconRef) -> Option<&'static BundledIcon> {
    bundled_large_icon(icon.as_str())
}

/// Resolves an [`IconRef`] token to its bundled asset.
///
/// Returns `None` for custom/external icon references that are not part of
/// the bundled symbolic set.
pub fn bundled_icon_for(icon: &IconRef) -> Option<&'static BundledIcon> {
    bundled_icon(icon.as_str())
}

/// 24x24 RGBA pixel representation of a bundled icon decoded from PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedIcon {
    pub token: &'static str,
    pub width: u32,
    pub height: u32,
    /// Straight-alpha RGBA pixels (white RGB with per-pixel alpha).
    pub rgba: Vec<u8>,
}

/// Decodes a bundled icon PNG into RGBA pixels without any system icon theme.
pub fn decode_bundled_icon(icon: &BundledIcon) -> Result<DecodedIcon, IconDecodeError> {
    decode_png_rgba(icon.token, icon.png)
}

/// Decodes an encoded PNG icon (24x24 RGBA) into straight-alpha RGBA pixels.
pub fn decode_png_rgba(token: &'static str, png: &[u8]) -> Result<DecodedIcon, IconDecodeError> {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(IconDecodeError("icon is not a PNG"));
    }
    let mut offset = 8;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut idat = Vec::new();
    while offset + 8 <= png.len() {
        let len = u32::from_be_bytes(png[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = &png[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or(IconDecodeError("invalid PNG length"))?;
        if data_end + 4 > png.len() {
            return Err(IconDecodeError("truncated PNG chunk"));
        }
        let data = &png[data_start..data_end];
        match kind {
            b"IHDR" => {
                if len < 13 {
                    return Err(IconDecodeError("invalid IHDR"));
                }
                width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                let bit_depth = data[8];
                color_type = data[9];
                let compression = data[10];
                let filter = data[11];
                let interlace = data[12];
                if bit_depth != 8
                    || !matches!(color_type, 2 | 6)
                    || compression != 0
                    || filter != 0
                    || interlace != 0
                {
                    return Err(IconDecodeError("unsupported PNG format"));
                }
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        offset = data_end + 4;
    }
    if width == 0 || height == 0 || idat.is_empty() {
        return Err(IconDecodeError("incomplete PNG"));
    }
    let bpp = if color_type == 6 { 4 } else { 3 };
    let raw = zlib_decompress(&idat, width as usize, height as usize, bpp)?;
    let stride = width as usize * bpp;
    let mut pixels = vec![0u8; stride * height as usize];
    let mut pos = 0usize;
    for y in 0..height as usize {
        let filter_type = raw[pos];
        pos += 1;
        let row = &raw[pos..pos + stride];
        pos += stride;
        let prev_row = if y == 0 {
            None
        } else {
            Some(pixels[(y - 1) * stride..y * stride].to_vec())
        };
        let out = &mut pixels[y * stride..(y + 1) * stride];
        let prev = prev_row.as_deref();
        for x in 0..stride {
            let left = if x >= bpp { out[x - bpp] } else { 0 };
            let up = prev.map(|p| p[x]).unwrap_or(0);
            let up_left = if x >= bpp {
                prev.map(|p| p[x - bpp]).unwrap_or(0)
            } else {
                0
            };
            let predictor = match filter_type {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                4 => paeth(left, up, up_left),
                _ => return Err(IconDecodeError("invalid PNG filter")),
            };
            out[x] = row[x].wrapping_add(predictor);
        }
    }
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    if bpp == 4 {
        rgba.extend_from_slice(&pixels);
    } else {
        for pixel in pixels.as_chunks::<3>().0 {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
    }
    Ok(DecodedIcon {
        token,
        width,
        height,
        rgba,
    })
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Minimal zlib/DEFLATE decoder for bundled PNG pixels (RFC 1950/1951).
fn zlib_decompress(
    data: &[u8],
    width: usize,
    height: usize,
    bpp: usize,
) -> Result<Vec<u8>, IconDecodeError> {
    if data.len() < 6 || (data[0] & 0x0f) != 8 {
        return Err(IconDecodeError("invalid zlib stream"));
    }
    let cmf = data[0] as u16;
    let flg = data[1] as u16;
    if (cmf * 256 + flg) % 31 != 0 {
        return Err(IconDecodeError("invalid zlib header"));
    }
    let mut bit_reader = BitReader::new(&data[2..]);
    let mut out = Vec::with_capacity((width * bpp + 1) * height);
    let mut bfinal = 0u8;
    while bfinal == 0 {
        bfinal = bit_reader.read_bits(1)? as u8;
        let btype = bit_reader.read_bits(2)?;
        match btype {
            0 => {
                bit_reader.align();
                let len = bit_reader.read_u16_le()? as usize;
                let nlen = bit_reader.read_u16_le()? as usize;
                if len != (!nlen & 0xffff) {
                    return Err(IconDecodeError("invalid stored DEFLATE block"));
                }
                out.extend_from_slice(bit_reader.read_bytes(len)?);
            }
            1 => {
                let (lit, dist) = fixed_huffman_tables()?;
                inflate_block(&mut bit_reader, &lit, &dist, &mut out)?;
            }
            2 => {
                let (lit, dist) = dynamic_huffman_tables(&mut bit_reader)?;
                inflate_block(&mut bit_reader, &lit, &dist, &mut out)?;
            }
            _ => return Err(IconDecodeError("invalid DEFLATE block type")),
        }
    }
    let expected = (width * bpp + 1) * height;
    if out.len() != expected {
        return Err(IconDecodeError("unexpected decompressed PNG size"));
    }
    Ok(out)
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, IconDecodeError> {
        if count == 0 {
            return Ok(0);
        }
        let mut value = 0u32;
        for i in 0..count {
            let byte = self
                .data
                .get(self.bit_pos / 8)
                .ok_or(IconDecodeError("truncated DEFLATE stream"))?;
            let bit = (byte >> (self.bit_pos % 8)) & 1;
            value |= (bit as u32) << i;
            self.bit_pos += 1;
        }
        Ok(value)
    }

    fn align(&mut self) {
        if self.bit_pos % 8 != 0 {
            self.bit_pos = (self.bit_pos / 8 + 1) * 8;
        }
    }

    fn read_u16_le(&mut self) -> Result<u16, IconDecodeError> {
        let a = self.read_bits(8)? as u16;
        let b = self.read_bits(8)? as u16;
        Ok(a | (b << 8))
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], IconDecodeError> {
        let start = self.bit_pos / 8;
        let end = start
            .checked_add(len)
            .ok_or(IconDecodeError("invalid stored block length"))?;
        if end > self.data.len() {
            return Err(IconDecodeError("truncated DEFLATE stream"));
        }
        self.bit_pos = end * 8;
        Ok(&self.data[start..end])
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, IconDecodeError> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len as usize >= counts.len() {
                return Err(IconDecodeError("invalid Huffman code length"));
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for len in 1..16 {
            offsets[len] = total;
            total += counts[len];
        }
        let mut symbols = vec![0u16; total as usize];
        for (symbol, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let index = offsets[len as usize] as usize;
                offsets[len as usize] += 1;
                symbols[index] = symbol as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, IconDecodeError> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            code |= reader.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let symbol_index = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(symbol_index)
                    .copied()
                    .ok_or(IconDecodeError("invalid Huffman symbol"));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(IconDecodeError("invalid Huffman code"))
    }
}

fn fixed_huffman_tables() -> Result<(Huffman, Huffman), IconDecodeError> {
    let mut lit_lengths = vec![0u8; 288];
    for (i, len) in lit_lengths.iter_mut().enumerate() {
        *len = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_lengths = vec![5u8; 32];
    Ok((
        Huffman::from_lengths(&lit_lengths)?,
        Huffman::from_lengths(&dist_lengths)?,
    ))
}

fn dynamic_huffman_tables(
    reader: &mut BitReader<'_>,
) -> Result<(Huffman, Huffman), IconDecodeError> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    let order = [
        16usize, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let mut code_lengths = [0u8; 19];
    for &symbol in &order[..hclen] {
        code_lengths[symbol] = reader.read_bits(3)? as u8;
    }
    let code_table = Huffman::from_lengths(&code_lengths)?;
    let mut lengths = Vec::with_capacity(hlit + hdist);
    while lengths.len() < hlit + hdist {
        let symbol = code_table.decode(reader)?;
        match symbol {
            0..=15 => lengths.push(symbol as u8),
            16 => {
                let previous = *lengths
                    .last()
                    .ok_or(IconDecodeError("invalid repeat code"))?;
                let repeat = reader.read_bits(2)? as usize + 3;
                for _ in 0..repeat {
                    lengths.push(previous);
                }
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                lengths.extend(std::iter::repeat_n(0, repeat));
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                lengths.extend(std::iter::repeat_n(0, repeat));
            }
            _ => return Err(IconDecodeError("invalid code length symbol")),
        }
    }
    if lengths.len() != hlit + hdist {
        return Err(IconDecodeError("invalid dynamic Huffman lengths"));
    }
    Ok((
        Huffman::from_lengths(&lengths[..hlit])?,
        Huffman::from_lengths(&lengths[hlit..])?,
    ))
}

fn inflate_block(
    reader: &mut BitReader<'_>,
    lit: &Huffman,
    dist: &Huffman,
    out: &mut Vec<u8>,
) -> Result<(), IconDecodeError> {
    const LENGTH_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LENGTH_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    loop {
        let symbol = lit.decode(reader)? as usize;
        if symbol < 256 {
            out.push(symbol as u8);
        } else if symbol == 256 {
            return Ok(());
        } else {
            let length_index = symbol - 257;
            if length_index >= LENGTH_BASE.len() {
                return Err(IconDecodeError("invalid length symbol"));
            }
            let length =
                LENGTH_BASE[length_index] + reader.read_bits(LENGTH_EXTRA[length_index])? as usize;
            let dist_symbol = dist.decode(reader)? as usize;
            if dist_symbol >= DIST_BASE.len() {
                return Err(IconDecodeError("invalid distance symbol"));
            }
            let distance =
                DIST_BASE[dist_symbol] + reader.read_bits(DIST_EXTRA[dist_symbol])? as usize;
            if distance == 0 || distance > out.len() {
                return Err(IconDecodeError("invalid distance"));
            }
            let start = out.len() - distance;
            for i in 0..length {
                let byte = out[start + (i % distance)];
                out.push(byte);
            }
        }
    }
}

/// Error returned when decoding a bundled icon fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconDecodeError(&'static str);

impl std::fmt::Display for IconDecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for IconDecodeError {}

impl Default for Theme {
    fn default() -> Self {
        Self::default_theme()
    }
}

impl Theme {
    /// Built-in default theme: dark base, fluorescent orange primary,
    /// fluorescent blue secondary.
    pub fn default_theme() -> Self {
        Self {
            colors: Colors {
                background: Color::opaque(0x0B, 0x0D, 0x12),
                surface: Color::opaque(0x14, 0x18, 0x21),
                primary: Color::opaque(0xFF, 0x8A, 0x1F),
                on_primary: Color::opaque(0x0B, 0x0D, 0x12),
                secondary: Color::opaque(0x00, 0xB8, 0xFF),
                on_secondary: Color::opaque(0x0B, 0x0D, 0x12),
                text: Color::opaque(0xF4, 0xF7, 0xFA),
                text_muted: Color::opaque(0xA6, 0xB0, 0xBF),
                border: Color::opaque(0x5D, 0x6B, 0x84),
                focus_ring: Color::opaque(0x5C, 0xE1, 0xFF),
                error: Color::opaque(0xFF, 0x5C, 0x74),
                warning: Color::opaque(0xFF, 0xC8, 0x57),
                success: Color::opaque(0x3E, 0xE0, 0x89),
                scrim: Color::new(0x00, 0x00, 0x00, 0xB3),
            },
            radii: Radii {
                small: 4.0,
                medium: 8.0,
                large: 14.0,
                pill: 999.0,
            },
            spacing: Spacing {
                xs: 2.0,
                small: 4.0,
                medium: 8.0,
                large: 12.0,
                xl: 16.0,
            },
            typography: Typography {
                font_family_ui: "Noto Sans".to_owned(),
                font_family_mono: "Noto Sans Mono".to_owned(),
                font_size_small: 12.0,
                font_size_body: 14.0,
                font_size_large: 18.0,
                font_size_title: 24.0,
                font_weight_regular: 400,
                font_weight_medium: 500,
                font_weight_bold: 700,
                line_height_body: 20.0,
            },
            icons: IconTokens {
                power: IconRef::new("power"),
                reboot: IconRef::new("reboot"),
                suspend: IconRef::new("suspend"),
                search: IconRef::new("search"),
                launcher: IconRef::new("launcher"),
                terminal: IconRef::new("terminal"),
                files: IconRef::new("files"),
                settings: IconRef::new("settings"),
                network: IconRef::new("network"),
                volume: IconRef::new("volume"),
                volume_muted: IconRef::new("volume_muted"),
                bluetooth: IconRef::new("bluetooth"),
                battery: IconRef::new("battery"),
                lock: IconRef::new("lock"),
                logout: IconRef::new("logout"),
                close: IconRef::new("close"),
                minimize: IconRef::new("minimize"),
                maximize: IconRef::new("maximize"),
                pin: IconRef::new("pin"),
            },
        }
    }
}

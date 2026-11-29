//! A tálcaikon és az ablakikon rajzolása futásidőben.
//!
//! Nincs szükség külső képfájlra: a `static/` mappa tartalmához hasonlóan
//! minden a binárisba kerül. Az ikon egy nyitott könyvet ábrázol a márkaszínű
//! háttéren, 4× szupermintavételezéssel a sima élekhez.

/// A márkaszin (`--brand` a felületen: `#1f5fa9`).
const BRAND: [u8; 3] = [31, 95, 169];
/// A könyv lapjainak színe.
const PAGE: [u8; 3] = [255, 255, 255];

/// Szupermintavételezés mértéke (élsimításhoz).
const SUPERSAMPLE: u32 = 4;

/// Egyszerű RGBA pixelpuffer.
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    /// Soronként `width * 4` bájt: R, G, B, A.
    pub pixels: Vec<u8>,
}

impl Rgba {
    fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    fn put(&mut self, x: u32, y: u32, color: [u8; 3], alpha: f32) {
        if x >= self.width || y >= self.height || alpha <= 0.0 {
            return;
        }
        let idx = ((y * self.width + x) * 4) as usize;
        let a = alpha.clamp(0.0, 1.0);
        let dst_a = self.pixels[idx + 3] as f32 / 255.0;
        let out_a = a + dst_a * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for (channel, value) in color.iter().enumerate() {
            let src = *value as f32;
            let dst = self.pixels[idx + channel] as f32;
            let blended = (src * a + dst * dst_a * (1.0 - a)) / out_a;
            self.pixels[idx + channel] = blended.round().clamp(0.0, 255.0) as u8;
        }
        self.pixels[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

/// Lekerekített téglalap kitöltése.
fn fill_rounded_rect(px: &mut Rgba, rect: [f32; 4], radius: f32, color: [u8; 3]) {
    let [x0, y0, x1, y1] = rect;
    let start_y = y0.floor().max(0.0) as u32;
    let end_y = y1.ceil().min(px.height as f32) as u32;
    let start_x = x0.floor().max(0.0) as u32;
    let end_x = x1.ceil().min(px.width as f32) as u32;
    let r = radius.max(0.0);

    for y in start_y..end_y {
        for x in start_x..end_x {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            if cx < x0 || cx > x1 || cy < y0 || cy > y1 {
                continue;
            }
            // A sarkokban körív, egyébként egyenes él.
            let dx = if cx < x0 + r {
                (x0 + r) - cx
            } else if cx > x1 - r {
                cx - (x1 - r)
            } else {
                0.0
            };
            let dy = if cy < y0 + r {
                (y0 + r) - cy
            } else if cy > y1 - r {
                cy - (y1 - r)
            } else {
                0.0
            };
            if dx * dx + dy * dy <= r * r {
                px.put(x, y, color, 1.0);
            }
        }
    }
}

/// Konvex négyszög kitöltése vízszintes pásztázással.
fn fill_quad(px: &mut Rgba, quad: [(f32, f32); 4], color: [u8; 3]) {
    let min_y = quad
        .iter()
        .map(|p| p.1)
        .fold(f32::MAX, f32::min)
        .floor()
        .max(0.0) as u32;
    let max_y = quad
        .iter()
        .map(|p| p.1)
        .fold(f32::MIN, f32::max)
        .ceil()
        .min(px.height as f32) as u32;

    for y in min_y..max_y {
        let scan = y as f32 + 0.5;
        let mut left = f32::MAX;
        let mut right = f32::MIN;
        for i in 0..4 {
            let (ax, ay) = quad[i];
            let (bx, by) = quad[(i + 1) % 4];
            // Félig nyílt intervallum, hogy a csúcsok ne számolódjanak kétszer.
            if (ay <= scan && by > scan) || (by <= scan && ay > scan) {
                let t = (scan - ay) / (by - ay);
                let x = ax + t * (bx - ax);
                left = left.min(x);
                right = right.max(x);
            }
        }
        if left > right {
            continue;
        }
        let start_x = left.floor().max(0.0) as u32;
        let end_x = right.ceil().min(px.width as f32) as u32;
        for x in start_x..end_x {
            px.put(x, y, color, 1.0);
        }
    }
}

/// A nyitott könyv ábrázolása normalizált (0..1) koordinátákkal.
fn draw_book(px: &mut Rgba) {
    let s = px.width as f32;
    let scale = |(x, y): (f32, f32)| (x * s, y * s);

    let left_page = [(0.46, 0.26), (0.16, 0.33), (0.16, 0.70), (0.46, 0.77)];
    let right_page = [(0.54, 0.26), (0.84, 0.33), (0.84, 0.70), (0.54, 0.77)];

    for page in [left_page, right_page] {
        fill_quad(
            px,
            [
                scale(page[0]),
                scale(page[1]),
                scale(page[2]),
                scale(page[3]),
            ],
            PAGE,
        );
    }
}

/// A kért méretű ikon előállítása (élsimított RGBA).
pub fn render(size: u32) -> Rgba {
    let hi = size.max(1) * SUPERSAMPLE;
    let mut big = Rgba::empty(hi, hi);

    let inset = 0.06 * hi as f32;
    fill_rounded_rect(
        &mut big,
        [inset, inset, hi as f32 - inset, hi as f32 - inset],
        0.16 * hi as f32,
        BRAND,
    );
    draw_book(&mut big);

    downsample(&big, size.max(1))
}

/// Box-szűrős lekicsinyítés a szupermintavételezett képből.
fn downsample(source: &Rgba, size: u32) -> Rgba {
    let factor = SUPERSAMPLE;
    let mut out = Rgba::empty(size, size);
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for dy in 0..factor {
                for dx in 0..factor {
                    let sx = x * factor + dx;
                    let sy = y * factor + dy;
                    let idx = ((sy * source.width + sx) * 4) as usize;
                    let alpha = source.pixels[idx + 3] as u32;
                    // Előre szorzott átlagolás az áttetsző élek helyes keveréséhez.
                    r += source.pixels[idx] as u32 * alpha;
                    g += source.pixels[idx + 1] as u32 * alpha;
                    b += source.pixels[idx + 2] as u32 * alpha;
                    a += alpha;
                }
            }
            let count = factor * factor;
            let idx = ((y * size + x) * 4) as usize;
            // `checked_div` adja a `None`-t, ha nincs egyetlen átlátszatlan minta sem.
            if let (Some(r), Some(g), Some(b)) =
                (r.checked_div(a), g.checked_div(a), b.checked_div(a))
            {
                out.pixels[idx] = r as u8;
                out.pixels[idx + 1] = g as u8;
                out.pixels[idx + 2] = b as u8;
            }
            out.pixels[idx + 3] = (a / count) as u8;
        }
    }
    out
}

/// Az ikon `ICO` fájlformátumban (az ablakikonhoz és az üzenetablakokhoz).
pub fn to_ico(size: u32) -> Vec<u8> {
    let image = render(size);
    let width = image.width;
    let height = image.height;
    let xor_len = (width * height * 4) as usize;
    // Az AND maszk sorai 4 bájtra igazítva, 1 bit/pixel.
    let mask_row = width.div_ceil(32) * 4;
    let mask_len = (mask_row * height) as usize;

    let mut out = Vec::with_capacity(22 + 40 + xor_len + mask_len);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // 1 = ikon
    out.extend_from_slice(&1u16.to_le_bytes()); // egy kép

    // ICONDIRENTRY
    out.push(if width >= 256 { 0 } else { width as u8 });
    out.push(if height >= 256 { 0 } else { height as u8 });
    out.push(0); // színpaletta nélkül
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // síkok
    out.extend_from_slice(&32u16.to_le_bytes()); // bitek/pixel
    let image_len = (40 + xor_len + mask_len) as u32;
    out.extend_from_slice(&image_len.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // kép kezdete

    // BITMAPINFOHEADER – a magasság kétszeres (XOR + AND).
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&((height * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(xor_len as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // XOR kép: BGRA, alulról felfelé.
    for y in (0..height).rev() {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            out.push(image.pixels[idx + 2]);
            out.push(image.pixels[idx + 1]);
            out.push(image.pixels[idx]);
            out.push(image.pixels[idx + 3]);
        }
    }

    // AND maszk: 32 bites alfa miatt minden bit 0 (átlátszóság az alfában).
    out.extend(std::iter::repeat(0u8).take(mask_len));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_has_expected_dimensions_and_alpha() {
        let image = render(32);
        assert_eq!(image.width, 32);
        assert_eq!(image.height, 32);
        assert_eq!(image.pixels.len(), 32 * 32 * 4);
        // A közepén látszania kell a könyvnek, a sarkok átlátszók.
        let center = ((16 * 32 + 16) * 4) as usize;
        assert!(image.pixels[center + 3] > 0, "a közepén legyen tartalom");
        assert_eq!(image.pixels[3], 0, "a bal felső sarok átlátszó");
    }

    #[test]
    fn ico_has_valid_header_and_offsets() {
        let ico = to_ico(32);
        assert_eq!(ico[0..2], [0, 0], "reserved");
        assert_eq!(ico[2..4], [1, 0], "típus = ikon");
        assert_eq!(ico[4..6], [1, 0], "egy kép");
        assert_eq!(ico[6], 32, "szélesség");
        assert_eq!(ico[7], 32, "magasság");
        assert_eq!(ico[8], 0, "nincs színpaletta");
        assert_eq!(ico[10..12], [1, 0], "síkok");
        assert_eq!(ico[12..14], [32, 0], "32 bit/pixel");
        let len = u32::from_le_bytes([ico[14], ico[15], ico[16], ico[17]]) as usize;
        let offset = u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]) as usize;
        assert_eq!(offset, 22, "a kép a fejlécek után kezdődik");
        assert_eq!(ico.len(), offset + len, "a hossz egyezik a fejléccel");
        let bi_width = i32::from_le_bytes([ico[26], ico[27], ico[28], ico[29]]);
        let bi_height = i32::from_le_bytes([ico[30], ico[31], ico[32], ico[33]]);
        assert_eq!(bi_width, 32);
        assert_eq!(bi_height, 64, "magasság = XOR + AND");
    }
}

// SPDX-License-Identifier: GPL-2.0-only
//! A frame painted by the processor, as a graphics chip would paint egui's triangles, and written
//! as a PNG file, so that somebody can look at a screen without a device.

use std::collections::HashMap;

use abfs_ui::egui::epaint::{Primitive, Vertex};
use abfs_ui::egui::{ClippedPrimitive, Color32, ColorImage, Mesh, Pos2, Rect, TextureId, Vec2};

/// A texture as egui's changes to it made it.
#[derive(Default)]
pub(crate) struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Texture {
    /// @image put in at @pos, or in place of the whole.
    pub(crate) fn apply(&mut self, image: &ColorImage, pos: Option<[usize; 2]>) {
        let [width, height] = image.resolution();
        let Some([left, top]) = pos else {
            (self.size, self.pixels) = ([width, height], image.pixels().to_vec());
            return;
        };
        for (i, row) in image.pixels().chunks_exact(width).enumerate() {
            let at = (top + i) * self.size[0] + left;
            self.pixels[at..at + width].copy_from_slice(row);
        }
    }

    /// The pixel at @uv, from 0 to 1 each way.
    fn at(&self, uv: Pos2) -> Color32 {
        let along = |part: f32, size: usize| ((part * size as f32) as usize).min(size - 1);
        self.pixels[along(uv.y, self.size[1]) * self.size[0] + along(uv.x, self.size[0])]
    }
}

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color32>,
}

/// Twice the area of the triangle @a, @b, @c; the sign tells which way round it goes.
fn area(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Whether a point exactly on the edge from @a to @b is of this triangle and not of the one beside
/// it.
fn owns(a: Pos2, b: Pos2) -> bool {
    b.y < a.y || (b.y == a.y && b.x > a.x)
}

impl Picture {
    pub(crate) fn of(
        primitives: &[ClippedPrimitive],
        textures: &HashMap<TextureId, Texture>,
        size: Vec2,
        density: f32,
    ) -> Picture {
        let pixels = |points: f32| (points * density).round() as usize;
        let (width, height) = (pixels(size.x), pixels(size.y));
        let mut picture = Picture {
            width,
            height,
            pixels: vec![Color32::BLACK; width * height],
        };
        for one in primitives {
            // egui paints nothing else unless it is asked to.
            if let Primitive::Mesh(mesh) = &one.primitive
                && let Some(texture) = textures.get(&mesh.texture_id)
            {
                picture.mesh(mesh, texture, one.clip_rect, density);
            }
        }
        picture
    }

    fn mesh(&mut self, mesh: &Mesh, texture: &Texture, clip: Rect, density: f32) {
        for corners in mesh.indices.as_chunks::<3>().0 {
            let corners = corners.map(|i| mesh.vertices[i as usize]);
            self.triangle(corners, texture, clip, density);
        }
    }

    fn triangle(&mut self, corners: [Vertex; 3], texture: &Texture, clip: Rect, density: f32) {
        let [a, mut b, mut c] = corners;
        for corner in [&mut b, &mut c] {
            corner.pos = (corner.pos.to_vec2() * density).to_pos2();
        }
        let a = Vertex {
            pos: (a.pos.to_vec2() * density).to_pos2(),
            ..a
        };
        if area(a.pos, b.pos, c.pos) < 0.0 {
            std::mem::swap(&mut b, &mut c);
        }
        let whole = area(a.pos, b.pos, c.pos);
        if whole <= 0.0 {
            return;
        }
        let clip = Rect::from_min_max(
            (clip.min.to_vec2() * density).round().to_pos2(),
            (clip.max.to_vec2() * density).round().to_pos2(),
        );
        let bounds = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
        let range = |from: f32, to: f32, max: usize| {
            let to = (to.ceil().max(0.0) as usize).min(max);
            (from.floor().max(0.0) as usize)..to
        };
        for y in range(bounds.top(), bounds.bottom(), self.height) {
            for x in range(bounds.left(), bounds.right(), self.width) {
                let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let inside = |from: Pos2, to: Pos2| {
                    let side = area(from, to, p);
                    (side > 0.0 || side == 0.0 && owns(from, to)).then_some(side / whole)
                };
                let (Some(of_a), Some(of_b), Some(of_c)) = (
                    inside(b.pos, c.pos),
                    inside(c.pos, a.pos),
                    inside(a.pos, b.pos),
                ) else {
                    continue;
                };
                if !clip.contains(p) {
                    continue;
                }
                let mix = |of: fn(&Vertex) -> f32| of(&a) * of_a + of(&b) * of_b + of(&c) * of_c;
                let texel = texture.at(Pos2::new(mix(|v| v.uv.x), mix(|v| v.uv.y)));
                let color = [
                    mix(|v| v.color.r().into()),
                    mix(|v| v.color.g().into()),
                    mix(|v| v.color.b().into()),
                    mix(|v| v.color.a().into()),
                ];
                let texel = texel.to_array().map(f32::from);
                let over: [f32; 4] = std::array::from_fn(|i| color[i] * texel[i] / 255.0);
                let pixel = &mut self.pixels[y * self.width + x];
                let under = pixel.to_array().map(f32::from);
                let left = 1.0 - over[3] / 255.0;
                let [r, g, b, a] =
                    std::array::from_fn(|i| (over[i] + under[i] * left).round() as u8);
                *pixel = Color32::from_rgba_premultiplied(r, g, b, a);
            }
        }
    }

    /// It as a PNG file (W3C, *Portable Network Graphics*), its data not compressed: "stored"
    /// blocks of RFC 1951 in the zlib form of RFC 1950.
    pub fn png(&self) -> Vec<u8> {
        /// The most bytes of a stored block.
        const BLOCK: usize = 0xffff;
        /// Eight bits for each of red, green and blue; the usual compression, filter and order.
        const RGB: [u8; 5] = [8, 2, 0, 0, 0];
        let mut rows = Vec::with_capacity(self.height * (1 + 3 * self.width));
        for row in self.pixels.chunks_exact(self.width) {
            rows.push(0); // no filter
            rows.extend(row.iter().flat_map(|c| [c.r(), c.g(), c.b()]));
        }
        let mut data = vec![0x78, 0x01];
        let blocks = rows.chunks(BLOCK);
        let last = blocks.len() - 1;
        for (i, block) in blocks.enumerate() {
            let len = block.len() as u16;
            data.push(u8::from(i == last));
            data.extend(len.to_le_bytes());
            data.extend((!len).to_le_bytes());
            data.extend(block);
        }
        data.extend(adler32(&rows).to_be_bytes());

        let side = |pixels: usize| (pixels as u32).to_be_bytes();
        let head = [&side(self.width)[..], &side(self.height), &RGB].concat();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (name, content) in [(b"IHDR", &head), (b"IDAT", &data), (b"IEND", &Vec::new())] {
            png.extend((content.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend(name);
            png.extend(content);
            let sum = crc32(&png[start..]);
            png.extend(sum.to_be_bytes());
        }
        png
    }
}

fn adler32(bytes: &[u8]) -> u32 {
    const PRIME: u32 = 65521;
    let (a, b) = bytes.iter().fold((1, 0), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % PRIME;
        (a, (b + a) % PRIME)
    });
    (b << 16) | a
}

fn crc32(bytes: &[u8]) -> u32 {
    const POLYNOMIAL: u32 = 0xedb8_8320;
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            let carry = crc & 1 != 0;
            (crc >> 1) ^ if carry { POLYNOMIAL } else { 0 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksums_are_those_of_their_standards() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn two_triangles_with_a_common_edge_paint_each_pixel_once() {
        let half = Color32::from_rgba_premultiplied(100, 100, 100, 128);
        let corner = |x, y| Vertex {
            pos: Pos2::new(x, y),
            uv: Pos2::ZERO,
            color: half,
        };
        let mesh = Mesh {
            indices: vec![0, 1, 2, 2, 1, 3],
            vertices: vec![
                corner(1.0, 1.0),
                corner(5.0, 1.0),
                corner(1.0, 5.0),
                corner(5.0, 5.0),
            ],
            texture_id: TextureId::default(),
        };
        let mut picture = Picture {
            width: 8,
            height: 8,
            pixels: vec![Color32::BLACK; 64],
        };
        let mut white = Texture::default();
        white.apply(&ColorImage::filled([1, 1], Color32::WHITE), None);
        let everywhere = Rect::from_min_max(Pos2::ZERO, Pos2::new(8.0, 4.0));
        picture.mesh(&mesh, &white, everywhere, 1.0);
        for (i, pixel) in picture.pixels.iter().enumerate() {
            let (x, y) = (i % 8, i / 8);
            let is_in = (1..5).contains(&x) && (1..4).contains(&y);
            assert_eq!(pixel.r(), if is_in { 100 } else { 0 }, "{x} {y}");
        }
    }

    #[test]
    fn a_picture_has_the_parts_of_a_png_file() {
        let picture = Picture {
            width: 300,
            height: 100,
            pixels: vec![Color32::WHITE; 300 * 100],
        };
        let png = picture.png();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\x2c\0\0\0\x64"));
        assert!(png.ends_with(&[b"IEND".as_slice(), &0xae42_6082_u32.to_be_bytes()].concat()));
        // Two blocks for 100 rows of 901 bytes.
        let around = 8 + 3 * 12 + 13 + 2 + 2 * 5 + 4;
        assert_eq!(png.len(), 100 * 901 + around);
    }
}

//! The pictures of the scenes and the items, and the two ways they load.
//!
//! The fast path is a tex3ds texture converted at build time (`make
//! 3ds-art`) and shipped in the romfs: `load_t3x_art` imports it into a
//! linear-memory GPU texture in one call, and the tap that asks for the
//! picture shows it. The games from the SD card carry PNGs instead: the
//! decode runs on its own thread, and lodepng turns the PNG into a linear
//! RGBA8 buffer; big pictures downscale to at most twice the page size
//! before the upload. The pixels convert to RGBA5551 and the upload
//! writes the 3DS texture layout: 8x8 tiles in row-major order, each tile
//! in the classic Z-order Morton interleave, verified against a
//! tex3ds-generated texture. The texture pads to powers of two (the GPU
//! requires them), and the subtexture carries the real size so the
//! drawing clips the padding away. The helper C functions in `c/images.c`
//! drive citro3d's texture init and upload.

use core::ffi::{c_int, c_uint, c_void};
use std::collections::{BTreeMap, BTreeSet};

use crate::c2d::*;

/// One decoded picture: the GPU texture with the real size in the
/// subtexture.
pub struct Image {
    pub tex: C3D_Tex,
    pub subtex: Tex3DS_SubTexture,
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { image_tex_delete(self.tex) };
    }
}

extern "C" {
    fn lodepng_decode32(
        out: *mut *mut u8,
        w: *mut c_uint,
        h: *mut c_uint,
        data: *const u8,
        insize: usize,
    ) -> c_int;
    fn free(ptr: *mut c_void);
    fn image_tex_new(w: c_int, h: c_int, soft: bool) -> C3D_Tex;
    fn image_tex_delete(tex: C3D_Tex);
    fn image_tex_load(tex: C3D_Tex, data: *const c_void);
    fn image_tex_import(data: *const u8, size: usize, subtex: *mut Tex3DS_SubTexture) -> C3D_Tex;
}

/// Morton order inside an 8x8 tile: the classic Z-order interleave, with the
/// x bits in the even positions and the y bits in the odd ones. Verified
/// against a tex3ds-generated texture of unique pixels: texel[morton(x, y)]
/// holds the image pixel (x, y), and the tiles run in row-major order.
const fn morton(x: u32, y: u32) -> usize {
    ((x & 1) | ((y & 1) << 1) | ((x & 2) << 1) | ((y & 2) << 2) | ((x & 4) << 2) | ((y & 4) << 3))
        as usize
}

/// The linear RGBA8 pixels of one PNG, decoded by lodepng. This is the slow
/// part (the inflate), and it runs on the decode thread.
pub unsafe fn decode_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut out: *mut u8 = std::ptr::null_mut();
    let mut w: c_uint = 0;
    let mut h: c_uint = 0;
    let error = lodepng_decode32(&mut out, &mut w, &mut h, bytes.as_ptr(), bytes.len());
    if error != 0 {
        return Err(format!("the PNG does not decode (error {error})"));
    }
    let (w, h) = (w as u32, h as u32);
    let mut pixels = Vec::from(std::slice::from_raw_parts(
        out,
        (w as usize) * (h as usize) * 4,
    ));
    free(out as *mut c_void);

    // Downscale pictures far beyond the page size: the display is 240 px
    // wide, so double that is plenty for the linear filter, and the
    // decimation is much cheaper than uploading full-size textures.
    let factor = w.div_ceil(432).max(h.div_ceil(660)).max(1);
    if factor > 1 {
        let (nw, nh) = (w.div_ceil(factor), h.div_ceil(factor));
        let mut small = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            for x in 0..nw {
                let base = (((y * factor).min(h - 1) * w + (x * factor).min(w - 1)) * 4) as usize;
                small.extend_from_slice(&pixels[base..base + 4]);
            }
        }
        pixels = small;
        return Ok((pixels, nw, nh));
    }
    Ok((pixels, w, h))
}

/// Averages a decoded picture down to the largest size that fits a box. The
/// GPU filter reads only four pixels, which breaks thin lines in a picture
/// that draws much smaller than its texture.
pub fn shrink(pixels: &[u8], w: u32, h: u32, (box_w, box_h): (u32, u32)) -> (Vec<u8>, u32, u32) {
    let scale = (box_w as f32 / w as f32).min(box_h as f32 / h as f32);
    if scale >= 1.0 {
        return (pixels.to_vec(), w, h);
    }
    let small_w = ((w as f32 * scale) as u32).max(1);
    let small_h = ((h as f32 * scale) as u32).max(1);
    let mut small = Vec::with_capacity((small_w * small_h * 4) as usize);
    for y in 0..small_h {
        let (top, bottom) = (
            y * h / small_h,
            ((y + 1) * h / small_h).max(y * h / small_h + 1),
        );
        for x in 0..small_w {
            let (left, right) = (
                x * w / small_w,
                ((x + 1) * w / small_w).max(x * w / small_w + 1),
            );
            let mut sum = [0u32; 3];
            let mut alpha = 0u32;
            for row in top..bottom {
                for column in left..right {
                    let base = ((row * w + column) * 4) as usize;
                    let a = u32::from(pixels[base + 3]);
                    for (channel, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(pixels[base + channel]) * a;
                    }
                    alpha += a;
                }
            }
            small.extend(sum.map(|total| (total / alpha.max(1)) as u8));
            small.push((alpha / ((bottom - top) * (right - left))) as u8);
        }
    }
    (small, small_w, small_h)
}

/// Uploads linear RGBA8 pixels as a GPU texture. A `soft` picture keeps its
/// half transparent edges, and takes twice the memory.
pub unsafe fn upload_rgba(pixels: &[u8], w: u32, h: u32, soft: bool) -> Result<Image, String> {
    if soft {
        // The PICA keeps RGBA8 as one word with red in the top byte.
        upload(pixels, (w, h), soft, u32::from_be_bytes)
    } else {
        // The PICA channel order for RGBA5551: red in the top five bits,
        // green next, blue next, alpha in bit 0. Verified against tex3ds's
        // encoder.
        upload(pixels, (w, h), soft, |[r, g, b, a]| {
            (((r >> 3) as u16) << 11)
                | ((((g >> 3) as u16) << 6) & 0x7c0)
                | ((((b >> 3) as u16) << 1) & 0x3e)
                | u16::from(a >= 128)
        })
    }
}

/// Tiles the pixels into a texture padded to powers of two. Pixels outside
/// the picture stay transparent.
unsafe fn upload<T: Copy + Default>(
    pixels: &[u8],
    (w, h): (u32, u32),
    soft: bool,
    pack: impl Fn([u8; 4]) -> T,
) -> Result<Image, String> {
    let pot_w = w.next_power_of_two().max(8);
    let pot_h = h.next_power_of_two().max(8);
    let tiles_x = pot_w / 8;
    let tiles_y = pot_h / 8;
    let mut tiled = vec![T::default(); (pot_w * pot_h) as usize];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            for py in 0..8u32 {
                for px in 0..8u32 {
                    let x = tx * 8 + px;
                    let y = ty * 8 + py;
                    if x < w && y < h {
                        let base = ((y * w + x) * 4) as usize;
                        let tile = (ty * tiles_x + tx) as usize;
                        tiled[tile * 64 + morton(px, py)] = pack([
                            pixels[base],
                            pixels[base + 1],
                            pixels[base + 2],
                            pixels[base + 3],
                        ]);
                    }
                }
            }
        }
    }

    let tex = image_tex_new(pot_w as c_int, pot_h as c_int, soft);
    if tex.is_null() {
        return Err(String::from("the texture does not allocate"));
    }
    image_tex_load(tex, tiled.as_ptr().cast());
    // The subtexture follows the tex3ds convention: `top` must stay above
    // `bottom` (v=1 at the image's first row, v=1-h/pot at the last), or
    // citro2d renders the picture rotated a quarter turn. The `.t3x`
    // textures of the dice carry these same values, which is why they
    // always showed upright.
    let subtex = Tex3DS_SubTexture {
        width: w as u16,
        height: h as u16,
        left: 0.0,
        top: 1.0,
        right: w as f32 / pot_w as f32,
        bottom: 1.0 - h as f32 / pot_h as f32,
    };
    Ok(Image { tex, subtex })
}

/// Imports a tex3ds texture from a file into a linear-memory GPU texture,
/// with its subtexture read out by value. The payload inflates straight
/// into the texture memory: no PNG walk, no per-pixel conversion, no
/// decode thread. The demo's art ships this way (`make 3ds-art` writes
/// the romfs textures); `None` when the file is missing or the import
/// fails, which is the ordinary case for the games from the SD card.
pub fn load_t3x_art(path: &str) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    unsafe {
        let mut subtex: Tex3DS_SubTexture = std::mem::zeroed();
        let tex = image_tex_import(bytes.as_ptr(), bytes.len(), &mut subtex);
        if tex.is_null() {
            return None;
        }
        Some(Image { tex, subtex })
    }
}

/// The pictures of one session, uploaded lazily by bundle-relative path and
/// kept alive until the story closes.
///
/// A picture that does not load stays here as `None`, so the player tries it
/// once and not on every redraw.
pub struct Cache {
    images: BTreeMap<String, Option<Image>>,
}

impl Cache {
    pub fn new() -> Self {
        Self {
            images: BTreeMap::new(),
        }
    }

    /// The picture by name, if it is already uploaded. The upload happens
    /// outside, because the decode runs on its own thread.
    pub fn peek(&self, name: &str) -> Option<&Image> {
        self.images.get(name)?.as_ref()
    }

    /// True after the first attempt to load the picture, good or bad.
    pub fn tried(&self, name: &str) -> bool {
        self.images.contains_key(name)
    }

    /// Drops the pictures with `mark` in their name that are not `shown`, when
    /// there are more than `most`.
    pub fn trim(&mut self, mark: char, most: usize, shown: &dyn Fn() -> BTreeSet<String>) {
        let marked = self.images.keys().filter(|name| name.contains(mark));
        if marked.count() > most {
            let shown = shown();
            self.images
                .retain(|name, _| !name.contains(mark) || shown.contains(name));
        }
    }

    /// Records the result of one load.
    pub fn insert(&mut self, name: &str, image: Option<Image>) {
        self.images.insert(name.to_owned(), image);
    }
}

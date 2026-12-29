//! Hand-written bindings to citro2d, plus the citro3d bits the player needs.
//!
//! This is the seed of the plan's `-sys` layer: only what the player uses is
//! bound, so the surface stays small and auditable. Static inline functions
//! from the C headers (C2D_SceneBegin, C2D_DrawRectSolid) get Rust helpers
//! here instead.
#![allow(non_camel_case_types)]

use core::ffi::{c_char, c_int, c_uint};

#[repr(C)]
pub struct C2D_TextBuf_s {
    _private: [u8; 0],
}
pub type C2D_TextBuf = *mut C2D_TextBuf_s;

#[repr(C)]
pub struct C2D_Font_s {
    _private: [u8; 0],
}
pub type C2D_Font = *mut C2D_Font_s;

#[repr(C)]
pub struct C3D_RenderTarget_s {
    _private: [u8; 0],
}
pub type C3D_RenderTarget = *mut C3D_RenderTarget_s;

#[repr(C)]
pub struct C3D_Tex_s {
    _private: [u8; 0],
}
pub type C3D_Tex = *mut C3D_Tex_s;

/// Tex3DS_SubTexture from tex3ds.h: the subrectangle of the texture the
/// image draws, with normalized texture coordinates.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Tex3DS_SubTexture {
    pub width: u16,
    pub height: u16,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// C2D_Image from citro2d's base.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct C2D_Image {
    pub tex: C3D_Tex,
    pub subtex: *const Tex3DS_SubTexture,
}

/// C2D_DrawParams from citro2d's base.h: position and size, the center of
/// rotation, the depth, and the rotation angle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct C2D_DrawParams {
    pub pos: [f32; 4],
    pub center: [f32; 2],
    pub depth: f32,
    pub angle: f32,
}

#[repr(C)]
pub struct C2D_ImageTint_s {
    _private: [u8; 0],
}
pub type C2D_ImageTint = *const C2D_ImageTint_s;

/// C2D_Text from citro2d's text.h.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct C2D_Text {
    pub buf: C2D_TextBuf,
    pub begin: usize,
    pub end: usize,
    pub width: f32,
    pub lines: u32,
    pub words: u32,
    pub font: C2D_Font,
}

// libctru enums, used as plain ints.
pub const GFX_TOP: c_int = 0;
pub const GFX_BOTTOM: c_int = 1;
pub const GFX_LEFT: c_int = 0;
/// C3D_DEFAULT_CMDBUF_SIZE from citro3d.
pub const C3D_DEFAULT_CMDBUF_SIZE: usize = 0x40000;

/// C3D_FRAME_SYNCDRAW from citro3d's renderqueue.h (BIT(0)).
pub const C3D_FRAME_SYNCDRAW: c_int = 1;

// citro2d text.h flags.
pub const C2D_WITH_COLOR: c_uint = 1 << 1;
pub const C2D_ALIGN_CENTER: c_uint = 2 << 2;

/// C2D_Color32 from citro2d's base.h.
pub const fn color32(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) | ((a as u32) << 24)
}

extern "C" {
    // citro3d
    pub fn C3D_Init(command_buffer_size: usize) -> bool;
    pub fn C3D_FrameBegin(flags: c_int) -> bool;
    pub fn C3D_FrameEnd(flags: c_int);
    pub fn C3D_FrameDrawOn(target: C3D_RenderTarget) -> bool;

    // citro2d base.h
    pub fn C2D_Init(max_objects: usize) -> bool;
    pub fn C2D_Prepare();
    pub fn C2D_Flush();
    pub fn C2D_SceneSize(width: u32, height: u32, tilt: bool);
    pub fn C2D_CreateScreenTarget(screen: c_int, side: c_int) -> C3D_RenderTarget;
    pub fn C2D_TargetClear(target: C3D_RenderTarget, color: u32);
    pub fn C2D_ViewReset();
    pub fn C2D_ViewTranslate(x: f32, y: f32);
    pub fn C2D_ViewShear(x: f32, y: f32);
    pub fn C2D_DrawImage(
        img: C2D_Image,
        params: *const C2D_DrawParams,
        tint: C2D_ImageTint,
    ) -> bool;
    pub fn C2D_DrawEllipse(
        x: f32,
        y: f32,
        z: f32,
        w: f32,
        h: f32,
        c0: u32,
        c1: u32,
        c2: u32,
        c3: u32,
    ) -> bool;
    pub fn C2D_DrawRectangle(
        x: f32,
        y: f32,
        z: f32,
        w: f32,
        h: f32,
        c0: u32,
        c1: u32,
        c2: u32,
        c3: u32,
    ) -> bool;

    // citro2d font.h
    pub fn C2D_FontLoad(filename: *const c_char) -> C2D_Font;
    pub fn C2D_FontFree(font: C2D_Font);

    // citro2d text.h
    pub fn C2D_TextBufNew(max_glyphs: usize) -> C2D_TextBuf;
    pub fn C2D_TextBufClear(buf: C2D_TextBuf);
    pub fn C2D_TextFontParse(
        text: *mut C2D_Text,
        font: C2D_Font,
        buf: C2D_TextBuf,
        string: *const c_char,
    ) -> *const c_char;
    pub fn C2D_TextOptimize(text: *const C2D_Text);
    pub fn C2D_TextGetDimensions(
        text: *const C2D_Text,
        scale_x: f32,
        scale_y: f32,
        out_width: *mut f32,
        out_height: *mut f32,
    );
    pub fn C2D_DrawText(
        text: *const C2D_Text,
        flags: c_uint,
        x: f32,
        y: f32,
        z: f32,
        scale_x: f32,
        scale_y: f32,
        ...
    ) -> bool;
}

/// C2D_SceneBegin from citro2d's base.h, as a Rust helper. The scene size
/// comes from the caller, because the C helper reads it out of the target
/// struct, which stays opaque here.
///
/// # Safety
/// `target` must be a render target the frame draws on.
pub unsafe fn scene_begin(target: C3D_RenderTarget, width: u32, height: u32) {
    C2D_Flush();
    C3D_FrameDrawOn(target);
    C2D_SceneSize(width, height, false);
}

/// C2D_DrawRectSolid from citro2d's base.h, as a Rust helper.
///
/// # Safety
/// Must run inside a prepared frame and scene.
pub unsafe fn rect_solid(x: f32, y: f32, z: f32, w: f32, h: f32, color: u32) -> bool {
    C2D_DrawRectangle(x, y, z, w, h, color, color, color, color)
}

/// C2D_DrawCircleSolid from citro2d's base.h, as a Rust helper, around a
/// centre instead of from a corner.
///
/// # Safety
/// Must run inside a prepared frame and scene.
pub unsafe fn circle_solid(x: f32, y: f32, z: f32, radius: f32, color: u32) -> bool {
    let side = radius * 2.0;
    C2D_DrawEllipse(
        x - radius,
        y - radius,
        z,
        side,
        side,
        color,
        color,
        color,
        color,
    )
}

/// C2D_DrawImageAt from citro2d's base.h, as a Rust helper: the image with
/// its top-left corner at x, y, scaled, unrotated.
///
/// # Safety
/// Must run inside a prepared frame and scene, with a live texture and
/// subtexture.
pub unsafe fn draw_image_at(
    img: C2D_Image,
    x: f32,
    y: f32,
    depth: f32,
    scale_x: f32,
    scale_y: f32,
) -> bool {
    let width = scale_x * (*img.subtex).width as f32;
    let height = scale_y * (*img.subtex).height as f32;
    let params = C2D_DrawParams {
        pos: [x, y, width, height],
        center: [0.0, 0.0],
        depth,
        angle: 0.0,
    };
    C2D_DrawImage(img, &params, std::ptr::null())
}

/// Draws a scaled image rotated around its centre, for the tumbling dice of
/// the roll card. `centre_x`, `centre_y` is where the centre of the image
/// lands: citro2d maps `center` to `pos[0..2]`, not the top-left corner.
///
/// # Safety
/// Must run inside a prepared frame and scene, with a live texture and
/// subtexture.
pub unsafe fn draw_image_rotated(
    img: C2D_Image,
    centre_x: f32,
    centre_y: f32,
    depth: f32,
    scale_x: f32,
    scale_y: f32,
    angle: f32,
) -> bool {
    let width = scale_x * (*img.subtex).width as f32;
    let height = scale_y * (*img.subtex).height as f32;
    let params = C2D_DrawParams {
        pos: [centre_x, centre_y, width, height],
        center: [width / 2.0, height / 2.0],
        depth,
        angle,
    };
    C2D_DrawImage(img, &params, std::ptr::null())
}

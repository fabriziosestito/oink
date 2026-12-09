// Texture helpers for the runtime-decoded images. C3D_TexInit and the
// texture parameter bits are C inlines, so the player drives them from here
// instead of hand-packing the citro3d structures from Rust. citro3d expects
// 3ds.h first, for the base types of libctru.
#include <3ds.h>
#include <stdlib.h>
#include <citro2d.h>

C3D_Tex* image_tex_new(int w, int h) {
    C3D_Tex* tex = malloc(sizeof(C3D_Tex));
    if (!tex) return NULL;
    if (!C3D_TexInit(tex, w, h, GPU_RGBA5551)) {
        free(tex);
        return NULL;
    }
    tex->param |= GPU_TEXTURE_MAG_FILTER(GPU_LINEAR) | GPU_TEXTURE_MIN_FILTER(GPU_LINEAR)
        | GPU_TEXTURE_WRAP_S(GPU_CLAMP_TO_EDGE) | GPU_TEXTURE_WRAP_T(GPU_CLAMP_TO_EDGE);
    return tex;
}

void image_tex_delete(C3D_Tex* tex) {
    if (!tex) return;
    C3D_TexDelete(tex);
    free(tex);
}

void image_tex_load(C3D_Tex* tex, const void* data) {
    C3D_TexLoadImage(tex, data, GPU_TEXFACE_2D, 0);
    C3D_TexFlush(tex);
}

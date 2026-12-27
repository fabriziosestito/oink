// One-off helper: downscales the oink mascot to the 48x48 icon the SMDH
// carries, compositing it over the player's PAPER color. Uses the vendored
// lodepng, so the host needs no image library. Box-average downscale keeps
// the small drawing readable.
#include "lodepng.h"
#include <stdio.h>
#include <stdlib.h>

#define PAPER_R 0xEA
#define PAPER_G 0xE8
#define PAPER_B 0xE1

// The composite of one box average. c_sum holds the c*a sums and a_sum the
// alpha sums, so the premultiplied color goes straight into the over-paper
// blend, and both sides stay inside 255.
static unsigned char blend(unsigned long c_sum, unsigned long a_sum, unsigned long n,
                           unsigned char paper) {
    unsigned long premul = c_sum / n / 255u + paper * (255u - a_sum / n) / 255u;
    if (premul > 255u) premul = 255u;
    return (unsigned char)premul;
}

int main(int argc, char** argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: %s in.png out.png 48\n", argv[0]);
        return 1;
    }
    unsigned char* img;
    unsigned w, h;
    unsigned err = lodepng_decode32_file(&img, &w, &h, argv[1]);
    if (err) {
        fprintf(stderr, "decode failed %u: %s\n", err, lodepng_error_text(err));
        return 1;
    }
    int out = atoi(argv[3]);
    unsigned char* dst = malloc(4u * (unsigned)out * (unsigned)out);
    for (int oy = 0; oy < out; oy++) {
        unsigned y0 = (unsigned)oy * h / (unsigned)out;
        unsigned y1 = (unsigned)(oy + 1) * h / (unsigned)out;
        if (y1 == y0) y1 = y0 + 1;
        for (int ox = 0; ox < out; ox++) {
            unsigned x0 = (unsigned)ox * w / (unsigned)out;
            unsigned x1 = (unsigned)(ox + 1) * w / (unsigned)out;
            if (x1 == x0) x1 = x0 + 1;
            unsigned long rs = 0, gs = 0, bs = 0, as = 0, n = 0;
            for (unsigned y = y0; y < y1; y++) {
                for (unsigned x = x0; x < x1; x++) {
                    const unsigned char* p = &img[4u * (y * w + x)];
                    rs += (unsigned long)p[0] * p[3];
                    gs += (unsigned long)p[1] * p[3];
                    bs += (unsigned long)p[2] * p[3];
                    as += p[3];
                    n++;
                }
            }
            unsigned char* d = &dst[4u * ((unsigned)oy * (unsigned)out + (unsigned)ox)];
            d[0] = blend(rs, as, n, PAPER_R);
            d[1] = blend(gs, as, n, PAPER_G);
            d[2] = blend(bs, as, n, PAPER_B);
            d[3] = 0xFF;
        }
    }
    err = lodepng_encode32_file(argv[2], dst, (unsigned)out, (unsigned)out);
    if (err) {
        fprintf(stderr, "encode failed %u: %s\n", err, lodepng_error_text(err));
        return 1;
    }
    free(img);
    free(dst);
    return 0;
}

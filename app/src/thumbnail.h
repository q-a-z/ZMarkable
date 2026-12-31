#pragma once
#include "preview_mix.h"
#define TW 120
#define TH 150
#define THUMB_BYTES (TW * TH + TW * TH / 9)

// One byte per pigment counter. A 12x12 tile cannot overflow a byte.
// Only opaque page pixels enter this reducer, after document dithering.
static inline uint64_t preview_bin(uint8_t v)
{
	static const uint64_t bin[256] = {
		[255] = 1ULL << 8, [192] = 1ULL << 8,
		[241] = 1ULL << 16, [242] = 1ULL << 24, [243] = 1ULL << 32,
		[244] = 1ULL << 40, [245] = 1ULL << 48, [246] = 1ULL << 56
	};
	return bin[v];
}

static inline unsigned preview_bits(const uint8_t *p, unsigned first)
{
	unsigned off = first / 8;
	return ((p[off] | ((unsigned)p[off + 1] << 8)) >> (first & 7)) & 4095;
}

static inline uint64_t page_tile(const uint8_t *src, const uint8_t *ink, unsigned start)
{
	uint64_t bins = 0;
	for (unsigned row = 0; row < 12; ++row) {
		unsigned i = start + row * 1440;
		const uint8_t *p = src + i;
		for (unsigned j = 0; j < 12; ++j) bins += preview_bin(p[j]);
		if (ink) {
			const unsigned plane = 1440 * 1800 / 8;
			unsigned a = preview_bits(ink, i);
			unsigned b = preview_bits(ink + plane, i);
			unsigned c = preview_bits(ink + 2 * plane, i);
			for (unsigned bits = a | b | c; bits; bits &= bits - 1) {
				unsigned j = __builtin_ctz(bits);
				unsigned id = ((a >> j) & 1) | (((b >> j) & 1) << 1) |
				              (((c >> j) & 1) << 2);
				bins -= preview_bin(p[j]);
				bins += 1ULL << (8 * id);
			}
		}
	}
	return bins;
}

static void reduce_page(uint8_t dst[THUMB_BYTES], const uint8_t *src, const uint8_t *ink)
{
	// Both cached sizes use the original samples in a single traversal.
	for (unsigned y = 0; y < TH; y += 3) {
		for (unsigned x = 0; x < TW; x += 3) {
			unsigned small[8] = {0};
			for (unsigned yy = y; yy < y + 3; yy++) {
				for (unsigned xx = x; xx < x + 3; xx++) {
					uint64_t bins = page_tile(src, ink, yy * 12 * 1440 + xx * 12);
					unsigned counts[8] = {0};
					if (bins) {
						for (unsigned k = 1; k < 8; ++k) {
							counts[k] = (uint8_t)(bins >> (8 * k));
							small[k] += counts[k];
						}
					}
					dst[yy * TW + xx] = bins ? preview_mix(counts, 144, xx, yy) : 0;
				}
			}
			dst[TW * TH + y / 3 * (TW / 3) + x / 3] =
				preview_mix(small, 1296, x / 3, y / 3);
		}
	}
}

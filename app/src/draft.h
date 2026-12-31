#pragma once
#include "parcel.h"
/* The Rust canvas is packed continuously, LSB first. PBM aligns each
 * scanline separately and the first pixel is the most significant bit. */
#define DRAFT_W    1620u
#define DRAFT_H    2160u
#define DRAFT_TOP  184u
#define DRAFT_LEN  (DRAFT_W * DRAFT_H / 8u)
#define PBM_HEADER "P4\n1620 2160\n"
#define PBM_START  (sizeof(PBM_HEADER) - 1)
#define PBM_STRIDE ((DRAFT_W + 7u) / 8u)
#define PBM_LEN    (PBM_START + PBM_STRIDE * DRAFT_H)
static inline void pbm_write(uint8_t *dest, const uint8_t *src)
{
	memcpy(dest, PBM_HEADER, PBM_START);
	memset(dest + PBM_START, 0, PBM_LEN - PBM_START);
	for (unsigned y = DRAFT_TOP; y < DRAFT_H; y++) {
		for (unsigned x = 0; x < DRAFT_W; x++) {
			unsigned i = y * DRAFT_W + x;
			if (src[i / 8] & (1u << (i % 8))) {
				dest[PBM_START + y * PBM_STRIDE + x / 8] |= 128u >> (x % 8);
			}
		}
	}
}
static inline bool pbm_load(uint8_t *dest, const uint8_t *src, size_t len)
{
	if (len != PBM_LEN || memcmp(src, PBM_HEADER, PBM_START)) {
		return false;
	}
	memset(dest, 0, DRAFT_LEN);
	for (unsigned y = DRAFT_TOP; y < DRAFT_H; y++) {
		for (unsigned x = 0; x < DRAFT_W; x++) {
			unsigned i = y * DRAFT_W + x;
			if (src[PBM_START + y * PBM_STRIDE + x / 8] & (128u >> (x % 8))) {
				dest[i / 8] |= 1u << (i % 8);
			}
		}
	}
	return true;
}

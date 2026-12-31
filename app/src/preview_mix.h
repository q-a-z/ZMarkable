#pragma once
#include <stdint.h>

// Pick one actual panel pigment by its area in the source region.
// Keep the screen anchored to thumbnail coordinates across repaints.
static inline uint8_t preview_mix(const unsigned counts[8], unsigned area,
                                  unsigned x, unsigned y)
{
	static const uint8_t rank[64] = {
		 0,48,12,60, 3,51,15,63, 32,16,44,28,35,19,47,31,
		 8,56, 4,52,11,59, 7,55, 40,24,36,20,43,27,39,23,
		 2,50,14,62, 1,49,13,61, 34,18,46,30,33,17,45,29,
		10,58, 6,54, 9,57, 5,53, 42,26,38,22,41,25,37,21
	};
	unsigned n = ((2 * rank[(y & 7) * 8 + (x & 7)] + 1) * area) >> 7;
	for (unsigned id = 1; id < 8; ++id) {
		if (n < counts[id]) return id == 1 ? 255 : 239 + id;
		n -= counts[id];
	}
	return 0;
}

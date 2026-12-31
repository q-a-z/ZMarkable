#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>

#define LIB_BASE_BYTES (16u << 20)
#ifdef FERRARI_LIBRARY_MAP
#include "library_map.h"
// All offsets are relative to B. The old file, its stamps and offsets stay put.
#define LIB_BYTES (3072u << 20)
#define LIB_FIRST (768u * 2048u)
#define LIB_LAST (3840u * 2048u - 1u)
#define LIB_DATA (769u * 2048u)
#define LIB_LIMIT (LIB_DATA + (LIB_BYTES - LIB_BASE_BYTES) / 512u)
#define SHOT_FIRST LIB_LIMIT
#define SHOT_BYTES (14u << 20)
_Static_assert(LIB_FIRST < LIB_DATA && SHOT_FIRST + SHOT_BYTES/512u < LIB_LAST, "B boundaries");
#ifndef LIB_HEAD
#define LIB_HEAD "ZMLIB01A" LIBRARY_KEY
#define LIB_FOOT "ZMLIB01B" LIBRARY_KEY
#endif
_Static_assert(sizeof(LIB_HEAD)==41 && sizeof(LIB_FOOT)==41, "guard length");
static inline uint32_t library_sector(uint32_t pos)
{
	return pos >= LIB_BASE_BYTES && pos < LIB_BYTES ?
		LIB_DATA + (pos - LIB_BASE_BYTES)/512u : 0;
}
#else
#define LIB_BYTES LIB_BASE_BYTES
#endif

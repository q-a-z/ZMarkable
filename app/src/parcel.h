/* One committed file, one uncommitted transfer. All calls under the same lock.
 * Remote names are metadata only. Never open a path supplied by a peer. */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#ifndef PARCEL_LIMIT
#define PARCEL_LIMIT (4u * 1024 * 1024)
#endif
struct parcel {
	uint32_t size;
	char name[64];
	uint8_t bytes[PARCEL_LIMIT];
};
struct inbox {
	struct parcel slot[2];
	unsigned live;
	uint32_t used;
	bool receiving;
};
static inline struct parcel *current(struct inbox *box)
{
	return &box->slot[box->live];
}
static inline struct parcel *staging(struct inbox *box)
{
	return &box->slot[1 - box->live];
}
static inline bool begin_file(struct inbox *box, const char *name, uint32_t size)
{
	size_t len = strlen(name);
	if (!len || len >= sizeof(staging(box)->name) || size > PARCEL_LIMIT || name[0] == '.') {
		return false;
	}
	for (size_t i = 0; i < len; i++) {
		if ((uint8_t)name[i] < 32 || name[i] == '/' || name[i] == '\\' || name[i] == 127) {
			return false;
		}
	}
	memcpy(staging(box)->name, name, len + 1);
	staging(box)->size = size;
	box->used = 0;
	box->receiving = true;
	return true;
}
static inline bool append_file(struct inbox *box, uint32_t offset, const uint8_t *p, size_t n)
{
	if (!box->receiving || offset != box->used || n > staging(box)->size - offset) {
		return false;
	}
	if (n) {
		memcpy(staging(box)->bytes + offset, p, n);
	}
	box->used += n;
	return true;
}
static inline bool finish_file(struct inbox *box)
{
	if (!box->receiving || box->used != staging(box)->size) {
		return false;
	}
	box->live = 1 - box->live;
	box->receiving = false;
	return true;
}

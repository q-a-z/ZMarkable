/* OBEX 1.0, single-object PUT over RFCOMM. No filesystem access. */
#pragma once
#include "parcel.h"
#define OPP_MTU 255
struct opp {
	bool connected, started, has_size, done;
	char name[64];
	uint32_t size, sent;
};
static inline unsigned be16(const uint8_t *p)
{
	return ((unsigned)p[0] << 8) | p[1];
}
static inline uint32_t be32(const uint8_t *p)
{
	return ((uint32_t)be16(p) << 16) | be16(p + 2);
}
static inline void put32(uint8_t *p, uint32_t v)
{
	p[0] = v >> 24;
	p[1] = v >> 16;
	p[2] = v >> 8;
	p[3] = v;
}
static inline bool opp_put(struct opp *s, struct inbox *box, const uint8_t *p, unsigned n)
{
	if (n < 3 || n > OPP_MTU || be16(p + 1) != n || !s->connected || s->done ||
	    (p[0] != 2 && p[0] != 0x82)) {
		return false;
	}
	bool final = p[0] == 0x82, end = false;
	for (unsigned i = 3; i < n;) {
		uint8_t type = p[i];
		unsigned kind = type >> 6;
		if (end || (kind < 2 && n - i < 3)) {
			return false;
		}
		unsigned hdr = kind < 2 ? 3 : 1;
		unsigned total = kind < 2 ? be16(p + i + 1) : (kind == 2 ? 2 : 5);
		if (total < hdr || total > n - i) {
			return false;
		}
		const uint8_t *v = p + i + hdr;
		unsigned len = total - hdr;
		if (type == 1) {
			if (s->name[0] || len < 4 || len % 2 || len > sizeof(s->name) * 2 ||
			    be16(v + len - 2)) {
				return false;
			}
			for (unsigned j = 0; j < len - 2; j += 2) {
				unsigned c = be16(v + j);
				if (c < 32 || c > 126) {
					return false;
				}
				s->name[j / 2] = c;
			}
		} else if (type == 0xc3) {
			if (s->has_size) {
				return false;
			}
			s->has_size = true;
			s->size = be32(v);
			if (s->size > PARCEL_LIMIT) {
				return false;
			}
		} else if (type == 0x48 || type == 0x49) {
			if (!s->started) {
				if (!s->has_size || !begin_file(box, s->name, s->size)) {
					return false;
				}
				s->started = true;
			}
			if (!append_file(box, box->used, v, len)) {
				return false;
			}
			end = type == 0x49;
		}
		i += total;
	}
	if (end != final) {
		return false;
	}
	if (final) {
		if (!s->started || !finish_file(box)) {
			return false;
		}
		s->done = true;
	}
	return true;
}
static inline unsigned opp_next(struct opp *s, const struct parcel *file, uint8_t out[OPP_MTU])
{
	if (!s->connected || s->done || !file->name[0]) {
		return 0;
	}
	unsigned i = 3;
	if (!s->started) {
		unsigned len = strlen(file->name);
		out[i++] = 1;
		out[i++] = 0;
		out[i++] = 5 + len * 2;
		for (unsigned j = 0; j <= len; j++) {
			out[i++] = 0;
			out[i++] = file->name[j];
		}
		out[i++] = 0xc3;
		put32(out + i, file->size);
		i += 4;
		s->started = true;
	}
	unsigned n = file->size - s->sent;
	if (n > OPP_MTU - i - 3) {
		n = OPP_MTU - i - 3;
	}
	s->done = (s->sent + n == file->size);
	out[0] = s->done ? 0x82 : 2;
	out[1] = 0;
	out[2] = i + 3 + n;
	out[i++] = s->done ? 0x49 : 0x48;
	out[i++] = 0;
	out[i++] = n + 3;
	memcpy(out + i, file->bytes + s->sent, n);
	s->sent += n;
	return i + n;
}

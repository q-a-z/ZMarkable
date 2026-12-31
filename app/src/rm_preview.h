// Read-only preview of line blocks. Unknown scene blocks are skipped.
#pragma once
#include <stdint.h>
#include <errno.h>
#include <string.h>
#include <stdlib.h>
static uint32_t rm_word(const uint8_t *p)
{
	uint32_t x;
	memcpy(&x, p, 4);
	return x;
}
static float rm_float(const uint8_t *p)
{
	float x;
	memcpy(&x, p, 4);
	return x;
}
static int rm_preview(const uint8_t *p, size_t n, uint8_t *ink, int w, int h)
{
	if (n < 43 || memcmp(p, "reMarkable .lines file, version=6", 33)) {
		return -ENOTSUP;
	}
	const uint8_t *end = p + n;
	memset(ink, 0, (size_t)w * h);
	int lines = 0, budget = 4000000;
	// A real page can contain only the layer tree and deleted items.
	// Never infer a blank page from a header or unrendered geometry alone.
	unsigned structure = 0;
	int nonempty = 0;
	p += 43;
	while (p < end) {
		if (end - p < 8) {
			return -EBADMSG;
		}
		uint32_t size = rm_word(p);
		unsigned ver = p[6], type = p[7];
		p += 8;
		if (size > (size_t)(end - p)) {
			return -EBADMSG;
		}
		const uint8_t *q = p;
		p += size;
		if (type == 1 || type == 2 || type == 4) {
			if (size >= 3 && q[0] == 0x1f) structure |= 1u << type;
			continue;
		}
		if (type != 5) {
			if (type != 0 && type != 8 && type != 9 && type != 10 &&
			    type != 13 && type != 14) nonempty = 1;
			continue;
		}
		if (ver != 1 && ver != 2) {
			nonempty = 1;
			continue;
		}
		for (int tag = 1; tag <= 4; tag++) {
			if (p - q < 3 || q[0] != (tag << 4 | 15)) {
				return -EBADMSG;
			}
			q += 2;
			while (q < p && (*q & 128)) {
				q++;
			}
			if (q == p) {
				return -EBADMSG;
			}
			q++;
		}
		if (p - q < 5 || *q != 0x54) {
			return -EBADMSG;
		}
		uint32_t deleted = rm_word(q + 1);
		q += 5;
		if (q == p) {
			if (!deleted) nonempty = 1;
			continue;
		}
		nonempty = 1;
		if (p - q < 6 || *q != 0x6c || rm_word(q + 1) > (uint32_t)(p - q - 5)) {
			return -EBADMSG;
		}
		const uint8_t *limit = q + 5 + rm_word(q + 1);
		q += 5;
		if (limit - q < 30 || q[0] != 3 || q[1] != 0x14 || q[6] != 0x24 || q[11] != 0x38 ||
		    q[20] != 0x44 || q[25] != 0x5c) {
			continue;
		}
		// Palette ids follow the indexed colours in version 6 Line blocks.
        static const uint8_t colors[] = {255,255,0,246,242,241,243,245,255,246,242,244,241,246};
        uint32_t color = rm_word(q + 7);
        uint8_t mark = color < sizeof(colors) ? colors[color] : 255;
        uint32_t tool = rm_word(q + 2), bytes = rm_word(q + 26),
			 stride = ver == 2 ? 14 : 24;
		q += 30;
		if (bytes > (uint32_t)(limit - q) || bytes % stride) {
			return -EBADMSG;
		}
		int a = 0, b = 0, first = 1;
		for (unsigned i = 0; i < bytes; i += stride, q += stride) {
			float x = rm_float(q), y = rm_float(q + 4),
			      width = ver == 2 ? (q[10] + 256 * q[11]) / 4.f : rm_float(q + 16);
			if (!(x >= -702 && x <= 702 && y >= 0 && y <= 1872 && width >= 0 &&
			      width <= 4096)) {
				first = 1;
				continue;
			}
			int u = (int)(w / 2 + x * h / 1872.f), v = (int)(y * h / 1872.f);
			if (first) {
				a = u;
				b = v;
				first = 0;
			}
			int dx = abs(u - a), dy = abs(v - b), steps = dx > dy ? dx : dy;
			int r = width > 16 ? 8 : (int)(width * 0.5f);
			if ((budget -= steps + 1) < 0) {
				return -EFBIG;
			}
			for (int j = 0; j <= steps; j++) {
				int cx = a + (u - a) * j / (steps ? steps : 1),
				    cy = b + (v - b) * j / (steps ? steps : 1);
				for (int yy = cy - r; yy <= cy + r; yy++) {
					for (int xx = cx - r; xx <= cx + r; xx++) {
						if ((unsigned)xx < (unsigned)w &&
						    (unsigned)yy < (unsigned)h) {
							ink[yy * w + xx] = (tool == 6 || tool == 8) ? 0 : mark;
						}
					}
				}
			}
			a = u;
			b = v;
			lines++;
		}
	}
	const unsigned tree = (1u << 1) | (1u << 2) | (1u << 4);
	return lines || (!nonempty && structure == tree) ? 0 : -ENODATA;
}

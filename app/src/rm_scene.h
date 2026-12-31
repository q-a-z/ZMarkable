// Version 6 tagged scene writer for a new single-layer page.
// Values are little-endian on both the AArch64 target and the test host.
#pragma once
#include <stdint.h>
#include <string.h>
#include <errno.h>
#include <stdbool.h>
struct ink_sample {
	uint16_t x, y;
	uint8_t width, pressure, tool, start, color, quarter;
};
struct writer {
	uint8_t *b;
	size_t len, cap;
	bool fail;
};
static void emit(struct writer *w, const void *p, size_t n)
{
	if (n > w->cap - w->len) {
		w->fail = true;
		return;
	}
	memcpy(w->b + w->len, p, n);
	w->len += n;
}
static void byte(struct writer *w, uint8_t v)
{
	emit(w, &v, 1);
}
static void word(struct writer *w, uint32_t v)
{
	emit(w, &v, 4);
}
static void id_tag(struct writer *w, int tag, int author, uint32_t idx)
{
	byte(w, (tag << 4) | 15);
	byte(w, author);
	while (idx >= 128) {
		byte(w, (idx & 127) | 128);
		idx >>= 7;
	}
	byte(w, idx);
}
static size_t begin_len(struct writer *w)
{
	word(w, 0);
	return w->len;
}
static void end_len(struct writer *w, size_t start)
{
	if (w->fail) {
		return;
	}
	uint32_t len = w->len - start;
	memcpy(w->b + start - 4, &len, 4);
}
static size_t begin_block(struct writer *w, uint8_t type, uint8_t min, uint8_t version)
{
	word(w, 0);
	byte(w, 0);
	byte(w, min);
	byte(w, version);
	byte(w, type);
	return w->len;
}
static void end_block(struct writer *w, size_t pos)
{
	if (w->fail) {
		return;
	}
	uint32_t len = w->len - pos;
	memcpy(w->b + pos - 8, &len, 4);
}
static void group(struct writer *w, bool layer)
{
	size_t block = begin_block(w, 2, 1, 2);
	id_tag(w, 1, 0, layer ? 11 : 1);
	byte(w, 0x2c);
	size_t l = begin_len(w);
	id_tag(w, 1, 0, layer ? 12 : 0);
	byte(w, 0x2c);
	size_t str = begin_len(w);
	byte(w, layer ? 7 : 0);
	byte(w, 1);
	if (layer) {
		emit(w, "Layer 1", 7);
	}
	end_len(w, str);
	end_len(w, l);
	byte(w, 0x3c);
	word(w, 5);
	id_tag(w, 1, 0, 0);
	byte(w, 0x21);
	byte(w, 1);
	end_block(w, block);
}
static int scene_encode(uint8_t *dst, size_t cap, const struct ink_sample *p, unsigned count,
			const uint8_t author[16])
{
	if (!count || !p[0].start) {
		return -EINVAL;
	}
	struct writer stream = {.b = dst, .cap = cap}, *w = &stream;
	static const char header[] = "reMarkable .lines file, version=6          ";
	emit(w, header, sizeof(header) - 1);
	size_t b = begin_block(w, 9, 1, 1);
	byte(w, 1);
	byte(w, 12);
	word(w, 19);
	byte(w, 16);
	emit(w, author, 16);
	byte(w, 1);
	byte(w, 0);
	end_block(w, b);
	b = begin_block(w, 0, 1, 1);
	id_tag(w, 1, 1, 1);
	byte(w, 0x21);
	byte(w, 1);
	byte(w, 0x31);
	byte(w, 0);
	end_block(w, b);
	b = begin_block(w, 10, 0, 1);
	for (int i = 1; i <= 5; i++) {
		byte(w, (i << 4) | 4);
		word(w, i == 1 || i == 3 || i == 4);
	}
	end_block(w, b);
	b = begin_block(w, 1, 1, 1);
	id_tag(w, 1, 0, 11);
	id_tag(w, 2, 0, 0);
	byte(w, 0x31);
	byte(w, 1);
	byte(w, 0x4c);
	word(w, 3);
	id_tag(w, 1, 0, 1);
	end_block(w, b);
	group(w, false);
	group(w, true);
	b = begin_block(w, 4, 1, 1);
	id_tag(w, 1, 0, 1);
	id_tag(w, 2, 0, 13);
	id_tag(w, 3, 0, 0);
	id_tag(w, 4, 0, 0);
	byte(w, 0x54);
	word(w, 0);
	byte(w, 0x6c);
	word(w, 4);
	byte(w, 2);
	id_tag(w, 2, 0, 11);
	end_block(w, b);
	unsigned previous = 0;
	for (unsigned i = 0, line = 16; i < count; line++) {
		b = begin_block(w, 5, 2, 2);
		id_tag(w, 1, 0, 11);
		id_tag(w, 2, 1, line);
		id_tag(w, 3, previous ? 1 : 0, previous);
		id_tag(w, 4, 0, 0);
		previous = line;
		byte(w, 0x54);
		word(w, 0);
		byte(w, 0x6c);
		size_t record = begin_len(w);
		byte(w, 3);
		byte(w, 0x14);
		word(w, p[i].tool);
		byte(w, 0x24);
		word(w, p[i].color);
		byte(w, 0x38);
		double scale = 1;
		emit(w, &scale, 8);
		byte(w, 0x44);
		word(w, 0);
		byte(w, 0x5c);
		size_t points = begin_len(w);
		do {
			float x = ((int)p[i].x - 810) * 1404.f / 1620.f,
			      y = p[i].y * 1872.f / 2160.f;
			emit(w, &x, 4);
			emit(w, &y, 4);
			uint16_t speed = 0, width = (uint16_t)p[i].width * 4 + p[i].quarter;
			emit(w, &speed, 2);
			emit(w, &width, 2);
			byte(w, 0);
			byte(w, p[i].pressure);
			i++;
		} while (i < count && !p[i].start);
		end_len(w, points);
		id_tag(w, 6, 0, 1);
		end_len(w, record);
		end_block(w, b);
		if (w->fail) {
			return -EFBIG;
		}
	}
	return w->len;
}

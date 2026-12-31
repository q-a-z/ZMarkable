// The pen owns live_ink. Only immutable snapshots cross to workers.
// A run stores one camera for consecutive points, not a transform per point.
#pragma once
#include "rm_scene.h"
#define SAMPLE_CAP 30000
#define VIEW_CAP 512
#define UNIT 256
#define CANVAS_LIMIT (1LL << 55)
struct note_view { int64_t x, y; uint32_t step, reserved; };
static const struct note_view native_view = {0, 0, UNIT, 0};
static struct note_view camera;
static inline bool view_valid(struct note_view v)
{
	return v.step >= 64 && v.step <= 1024 && !v.reserved &&
	       v.x >= -CANVAS_LIMIT && v.x <= CANVAS_LIMIT &&
	       v.y >= -CANVAS_LIMIT && v.y <= CANVAS_LIMIT;
}
struct ink_run { struct note_view view; uint32_t first, pad; };
struct ink_track {
	unsigned count, runs;
	bool incomplete;
	struct ink_run run[VIEW_CAP];
	struct ink_sample point[SAMPLE_CAP];
};
_Static_assert(sizeof(struct ink_sample)==10 && sizeof(struct ink_run)==32, "v3 track ABI");
static struct ink_track live_ink;
static unsigned redo_end;
static void track_reset(bool incomplete)
{
	live_ink.count = live_ink.runs = redo_end = 0;
	live_ink.incomplete = incomplete;
}
static void track_copy(struct ink_track *to, const struct ink_track *from)
{
	unsigned n = from->runs;
	while (n && from->run[n-1].first >= from->count) n--;
	to->runs = n;
	to->count = from->count;
	to->incomplete = from->incomplete;
	memcpy(to->run, from->run, n * sizeof(*to->run));
	memcpy(to->point, from->point, from->count * sizeof(*to->point));
}
static void track_add(struct ink_sample p)
{
	struct ink_track *t = &live_ink;
	if (t->count == SAMPLE_CAP) { t->incomplete = true; return; }
	// Undo retains the redo tail until the first replacement point.
	while (t->runs && t->run[t->runs-1].first >= t->count) t->runs--;
	struct note_view v = camera.step ? camera : native_view;
	if (!t->runs || memcmp(&t->run[t->runs-1].view, &v, sizeof(v))) {
		if (t->runs == VIEW_CAP) { t->incomplete = true; return; }
		t->run[t->runs++] = (struct ink_run){v,t->count,0};
		p.start = 1;
	}
	t->point[t->count++] = p;
	redo_end = 0;
}
// Fit one complete document, never each viewport separately. Preserve
// original page placement when all points are within the initial sheet.
static int track_export(const struct ink_track *t, struct ink_sample *out)
{
	if (t->incomplete) return -ENOTSUP;
	if (!t->count) return -ENODATA;
	int64_t left=0, top=0, right=1620*UNIT, bottom=2160*UNIT;
	for (unsigned pass=0; pass<2; pass++) {
		int64_t scale = (right-left+1619)/1620;
		int64_t sy = (bottom-top+2159)/2160;
		if (scale < sy) scale = sy;
		for (unsigned i=0, k=0; i<t->count; i++) {
			while (k+1<t->runs && t->run[k+1].first<=i) k++;
			const struct note_view v = t->run[k].view;
			struct ink_sample p = t->point[i];
			int64_t x = v.x + (int64_t)p.x*v.step;
			int64_t y = v.y + ((int64_t)p.y-184)*v.step + 184*UNIT;
			int64_t w = (int64_t)p.width*v.step;
			if (!pass) {
				if (x-w/2<left) left=x-w/2;
				if (y-w/2<top) top=y-w/2;
				if (x+w/2>=right) right=x+w/2+1;
				if (y+w/2>=bottom) bottom=y+w/2+1;
			} else {
				p.x = (x-left)/scale;
				p.y = (y-top)/scale;
				// .rm encodes widths in quarter-pixel units.
				int64_t q = (4*w+scale/2)/scale;
				q = q<1 ? 1 : q>1023 ? 1023 : q;
				p.width = q/4;
				p.quarter = q%4;
				out[i] = p;
			}
		}
	}
	return 0;
}

// Shared Note/PDF page record. The directory key is the stable page ID.
// Low bit of a sector-aligned address marks the envelope. Older readers
// reject the unaligned address instead of treating metadata as legacy ink.
#include "document_ink.h"
enum page_kind { DOC_PDF=1, DOC_NOTE=2, DOC_CANVAS=3 };
struct page_footer {
	uint32_t magic, kind, pixels, points, runs, incomplete, revision, reserved;
	uint8_t key[32];
};
_Static_assert(sizeof(struct page_footer)==64,"page v3");
static struct ink_track queued_ink;
static unsigned opened_points, opened_revision;
static uint32_t page_offset(const struct layer_entry *e) { return e->pos & ~1u; }
static unsigned page_bytes(const struct ink_track *t)
{
	return sizeof(struct page_footer) + (t ? t->count*sizeof(*t->point)+t->runs*sizeof(*t->run) : 0);
}
// Write the raster and its corresponding geometry under one digest.
// An incomplete track must never be published as a complete notebook.
static int seal_with_track(const uint8_t key[32], unsigned kind, unsigned pixels, const struct ink_track *t)
{
	if (!pixels) return 0;
	if (pixels > sizeof(packed_layer) || page_bytes(t)>sizeof(packed_layer)-pixels)
		return -ENOSPC;
	struct page_footer h = {.magic=0x33444d5a, .kind=kind, .pixels=pixels,
		.revision=current_dir.seq+1, .incomplete=1};
	memcpy(h.key,key,32);
	unsigned at=pixels;
	if (t) {
		h.points=t->count;
		h.runs=t->runs;
		h.incomplete=t->incomplete || !t->count;
		unsigned bytes=h.runs*sizeof(*t->run);
		memcpy(packed_layer+at,t->run,bytes);
		at+=bytes;
		bytes=h.points*sizeof(*t->point);
		memcpy(packed_layer+at,t->point,bytes);
		at+=bytes;
	}
	memcpy(packed_layer+at,&h,sizeof(h));
	return at+sizeof(h);
}
static int page_seal(const uint8_t key[32], unsigned kind, unsigned pixels)
{
	return seal_with_track(key,kind,pixels,kind==DOC_PDF ? NULL : &queued_ink);
}
// Caller holds bitmap_lock. Only notes_open requests a track restore.
// Gallery, PDF previews and panning cannot replace the active stroke log.
static int page_read(const struct layer_entry *e, unsigned kind, bool restore)
{
	if (!e->len || e->len>sizeof(packed_layer)) return -EBADMSG;
	TRY(annotation_io(page_offset(e),packed_layer,e->len,false));
	uint8_t check[32];
	TRY(digest(packed_layer,e->len,check));
	if (memcmp(check,e->hash,32)) return -EBADMSG;
	if (!(e->pos&1)) {
		if (restore) track_reset(true);
		return e->len;
	}
	struct page_footer h;
	if (e->len<sizeof(h)) return -EBADMSG;
	memcpy(&h,packed_layer+e->len-sizeof(h),sizeof(h));
	if (h.magic!=0x33444d5a || h.kind!=kind || h.reserved || h.incomplete>1 ||
	    !h.revision || h.revision>current_dir.seq || memcmp(h.key,e->key,32) ||
	    !h.pixels || h.pixels>e->len || h.points>SAMPLE_CAP || h.runs>VIEW_CAP ||
	    (!!h.points != !!h.runs) || (!h.points && !h.incomplete) ||
	    (kind==DOC_PDF && h.points)) return -EBADMSG;
	unsigned runs=h.runs*sizeof(struct ink_run), points=h.points*sizeof(struct ink_sample);
	if (e->len-sizeof(h)!=h.pixels+runs+points) return -EBADMSG;
	if (restore) {
		track_reset(true);
		memcpy(live_ink.run,packed_layer+h.pixels,runs);
		memcpy(live_ink.point,packed_layer+h.pixels+runs,points);
		for (unsigned i=0;i<h.runs;i++) {
			struct ink_run *r=&live_ink.run[i];
			if (!view_valid(r->view) || r->pad || r->first>=h.points ||
			    (i ? r->first<=live_ink.run[i-1].first : r->first!=0) ||
			    !live_ink.point[r->first].start) return -EBADMSG;
		}
		live_ink.count=h.points;
		live_ink.runs=h.runs;
		live_ink.incomplete=h.incomplete;
		opened_points=h.points;
		opened_revision=h.revision;
	}
	return h.pixels;
}

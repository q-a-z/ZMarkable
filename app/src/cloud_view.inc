#define VW 1440
#define VH 1800
static uint8_t view_pixels[VW * VH], book_data[4u << 20];
static int view_count, view_error;
static uint32_t view_index, view_page;
static atomic_t rendering;
static bool preview_request;
static atomic_t thumb_skips, thumb_failures, last_thumb_rc, reader_opens, last_reader_rc;
static atomic_t missing_book, missing_ink, missing_index;
static atomic_t last_pages, last_page, last_ms, last_hit;
extern int render_book(const uint8_t *, int (*)(size_t,uint8_t *,size_t), size_t, int, int, int *, uint8_t *, int, int);
#include "rm_preview.h"
static int ink_index(struct doc *d, int n,unsigned page,unsigned *total)
{
	// Order local pages by UUID occurrence in the document content when available.
	static struct page_ref {
		uint32_t order, index;
	} pages[PARTS];
	unsigned count = 0;
	int length = 0;
	for (int k = 0; k < n; k++) {
		if (member(d, files[k].name, ".content")) {
			length = object_read(files[k].hash, false, false);
			if (length < 0) {
				length = 0;
			}
			break;
		}
	}
	buf[length] = 0;
	for (int i = 0; i < n; i++) {
		const char *path = files[i].name, *slash = strrchr(path, '/');
		if (!ink_entry(path)) {
			continue;
		}
		char id[37];
		memcpy(id, slash + 1, 36);
		id[36] = 0;
		const char *where = strstr((char *)buf, id);
		uint32_t order = where ? (uint32_t)(where - (char *)buf) : UINT32_MAX;
		unsigned at = count++;
		while (at && pages[at - 1].order > order) {
			pages[at] = pages[at - 1];
			at--;
		}
		pages[at] = (struct page_ref){order, i};
	}
	*total=count;
	if (page >= count) {
		if (d->partial) atomic_inc(&missing_ink);
		return d->partial ? -ENOENT : -ENODATA;
	}
	return pages[page].index;
}
static int render_ink(struct doc *d,int n){
    unsigned count=0;
    int i=ink_index(d,n,view_page,&count);
    view_count=count;
    TRY(i);
    int len=object_read(files[i].hash,false,false);
	if (len == -ENOENT) atomic_inc(&missing_ink);
	TRY(len);
	return rm_preview(buf, len, view_pixels, VW, VH);
}
extern void close_book(void);
static char opened[65];
static uint32_t opened_len, opened_off;
static int read_book(size_t offset, uint8_t *dst, size_t n)
{
	if (offset > opened_len || n > opened_len - offset) return -ERANGE;
	return cloud_io(opened_off + offset, dst, n, false);
}
static int opened_kind;
extern int reader_kind(void);
static int page_ms, cache_hit;
static void remember_thumb(void);
#include "pdf_view.inc"
static int paint_book(void)
{
	int rc = render_book(book_data, opened_len > sizeof(book_data) ? read_book : NULL, opened_len, opened_kind, view_page, &view_count,
			     view_pixels, VW, VH);
	if (rc) {
		opened[0] = 0;
	}
	return rc;
}
static int render_local(void)
{
	cache_hit = 0;
	if (view_index < db.n && opened[0] && !strcmp(db.docs[view_index].local, opened)) {
		cache_hit = 1;
		return paint_book();
	}
	close_book();
	opened[0] = 0;
	work = db;
	if (view_index >= work.n) {
		return -EINVAL;
	}
	struct doc *d = work.docs + view_index;
	int fmt, n = document_index(d->local, false, &fmt);
	if (n == -ENOENT) atomic_inc(&missing_index);
	TRY(n);
	for (int k = 0; k < n; k++) {
		struct entry *e = files + k;
		int format = book_member(d->id, e->name);
		if (!format) {
			continue;
		}
		uint8_t key[32], check[32];
		TRY(unhex(e->hash, key));
		struct object *o = lookup(key);
		if (!o) {
			atomic_inc(&missing_book);
			return -ENOENT;
		}
		if (o->len != e->size || !o->len || o->off > END || o->len > END - o->off)
			return -EBADMSG;
		if (o->len > sizeof(book_data)) {
			TRY(verify_local_object(o->off, o->len, key));
		} else {
			for (unsigned off = 0; off < o->len; off += CHUNK) {
				TRY(cloud_io(o->off + off, book_data + off, MIN(o->len - off, CHUNK), false));
				k_msleep(1);
			}
			TRY(digest(book_data, o->len, check));
			if (memcmp(key, check, 32)) return -EBADMSG;
		}
		opened_off = o->off;
#ifdef FERRARI_PDF_INK
		memcpy(book_hash, key, 32);
#endif
		opened_len = o->len;
		opened_kind = format;
		strcpy(opened, d->local);
		return paint_book();
	}
	return render_ink(d, n);
}
static int queue_page(uint32_t idx, uint32_t page, bool preview)
{
#ifdef FERRARI_PDF_INK
	if (editing) {
		return -EBUSY;
	}
#endif
	if (!atomic_get(&paired) || !atomic_cas(&busy, 0, 1)) {
		return -EBUSY;
	}
	atomic_set(&rendering, 1);
	preview_request = preview;
	view_index = idx;
	view_page = page;
	view_count = 0;
	op = 11;
	k_sem_give(&trigger);
	return 0;
}
int cloud_open_page(uint32_t idx, uint32_t page)
{
	return queue_page(idx, page, false);
}
int cloud_paint_page(uint32_t idx, uint32_t page, uint8_t *dst)
{
	if (atomic_get(&rendering)) {
		return -EAGAIN;
	}
	if (preview_request || view_index != idx || view_page != page) {
		return -ESTALE;
	}
	if (view_error) {
		return view_error;
	}
	if (view_count <= 0) {
		return -ENODATA;
	}
	for (int y = 0; y < VH; y++) {
		memcpy(dst + (180 + y) * 1620 + 90, view_pixels + y * VW, VW);
	}
	compose_layer(dst);
	return view_count;
}

#include "thumbnail.h"
BUILD_ASSERT(VW == TW * 12 && VH == TH * 12);
// Owned by the local reader worker, shared with Library under db_lock.
// No paths, pages or thumbnails are written to the workspace record.
struct thumb {
	char id[64], local[65];
	uint32_t page, seq;
	bool ready;
	uint8_t pixels[THUMB_BYTES];
};
static struct thumb thumbs[12];
static unsigned slot_next;
static atomic_t thumb_hits, thumb_draws, thumb_us;
static struct thumb *lookup_thumb(const struct doc *doc, uint32_t page)
{
	for (unsigned j = 0; j < ARRAY_SIZE(thumbs); j++) {
		struct thumb *t = &thumbs[j];
		if ((t->ready || t->seq == db.seq) && t->id[0] && t->page == page && !strcmp(t->id, doc->id) &&
		    !strcmp(t->local, doc->local)) return t;
	}
	return NULL;
}

static void remember_thumb(void)
{
	static uint8_t reduced[THUMB_BYTES];
	if (view_index >= db.n) return;
	const uint8_t *ink = NULL;
#ifdef FERRARI_PDF_INK
	if (layer_status == 1) ink = layer_bits;
#endif
	bool ready = !view_error && view_count > 0;
	if (ready) {
		uint32_t start = k_cycle_get_32();
		reduce_page(reduced, view_pixels, ink);
		atomic_set(&thumb_us, k_cyc_to_us_floor32(k_cycle_get_32() - start));
	}
	k_mutex_lock(&db_lock, K_FOREVER);
	const struct doc *doc = &db.docs[view_index];
	struct thumb *t = lookup_thumb(doc, view_page);
	if (!t) t = &thumbs[slot_next++ % ARRAY_SIZE(thumbs)];
	memcpy(t->id, doc->id, sizeof(t->id));
	memcpy(t->local, doc->local, sizeof(t->local));
	t->page = view_page;
	t->seq = db.seq;
	t->ready = ready;
	if (ready) {
		memcpy(t->pixels, reduced, sizeof(reduced));
		atomic_inc(&thumb_draws);
	}
	k_mutex_unlock(&db_lock);
}

int cloud_thumbnail(uint32_t idx, uint32_t page, uint8_t *dst)
{
	k_mutex_lock(&db_lock, K_FOREVER);
	struct thumb *t = idx < db.n ? lookup_thumb(&db.docs[idx], page) : NULL;
	bool ready = t && t->ready;
	bool missing = !t && idx < db.n;
	if (missing && body_offline(idx)) {
		missing = false;
		atomic_inc(&thumb_skips);
	}
	if (ready) {
		memcpy(dst, t->pixels, THUMB_BYTES);
		atomic_inc(&thumb_hits);
	}
	k_mutex_unlock(&db_lock);
	// A miss uses the existing serialized local renderer. Never wait here.
	// Failed pages are negative-cached until reopened or the revision changes.
	if (missing) queue_page(idx, page, true);
	return ready;
}

// One worker and one pixel buffer. Report completed opens independently from
// background work. Never publish a thumbnail as the visible reader page.
static void finish_page(void)
{
	uint32_t started = k_uptime_get_32();
	view_error = render_local();
	load_pdf_layer();
	page_ms = k_uptime_get_32() - started;
	remember_thumb();
	if (preview_request) {
		atomic_set(&last_thumb_rc, view_error);
		if (view_error) atomic_inc(&thumb_failures);
	} else {
		atomic_set(&last_reader_rc, view_error);
		atomic_set(&last_pages, view_count);
		atomic_set(&last_page, view_page + 1);
		atomic_set(&last_hit, cache_hit);
		atomic_set(&last_ms, page_ms);
		atomic_inc(&reader_opens);
	}
}

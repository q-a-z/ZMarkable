// Each slot has a distinct namespace from SHA-256 PDF layer keys.
// No toolbar, runtime pointer, cloud index or token is serialized.

#define NOTE_TOP (184u * 1620u / 8u)
#define NOTE_LEN (3u * NOTE_PLANE)
#define NOTE_PLANE ((2160u - 184u) * 1620u / 8u)
_Static_assert(NOTE_LEN + (NOTE_LEN + 1)/2 + NOTE_LEN/128 + 2 <= sizeof(packed_layer),
               "worst case alternating zero/literal runs");
#ifndef __ZEPHYR__
static int note_bitmap(unsigned slot, uint8_t *bits, bool save)
{
	if (slot >= NOTE_SLOTS) return -EINVAL;
	uint8_t key[32] = "ZMarkable local draft v1";
	key[31] = slot;
	BITMAP_LOCK();
	int rc = save ? bitmap_store(key, bits, NOTE_LEN) : bitmap_load(key, bits, NOTE_LEN);
	BITMAP_UNLOCK();
	return rc;
}
#endif
#include "note_canvas.inc"
#ifdef __ZEPHYR__
static K_SEM_DEFINE(note_free, 1, 1);
static unsigned thumb_valid;
static unsigned opened_note = NOTE_SLOTS;
void draft_forget(void);
#endif
#include "note_catalog.inc"
#include "preview_mix.h"
#define NOTE_TW 252u
#define NOTE_TH 308u
#define NOTE_THUMB (NOTE_TW * NOTE_TH)

// Each output cell covers six or seven rows and columns. Pack rows
// into separate bytes to count a whole cell with a few bit operations.
static inline unsigned note_row(const uint8_t *plane, unsigned i, unsigned mask)
{
	unsigned off = i / 8;
	unsigned v = plane[off];
	if (off + 1 < NOTE_PLANE) v |= (unsigned)plane[off + 1] << 8;
	return (v >> (i & 7)) & mask;
}
static void note_reduce(const uint8_t *bits, uint8_t *dst)
{
	for (unsigned y = 0; y < NOTE_TH; ++y) {
		unsigned top = y * 1976 / NOTE_TH, end = (y + 1) * 1976 / NOTE_TH;
		for (unsigned x = 0; x < NOTE_TW; ++x) {
			unsigned left = x * 1620 / NOTE_TW;
			unsigned w = (x + 1) * 1620 / NOTE_TW - left;
			unsigned mask = (1u << w) - 1;
			uint64_t a = 0, b = 0, c = 0;
			for (unsigned row = top; row < end; ++row) {
				unsigned i = row * 1620 + left;
				a = (a << 8) | note_row(bits, i, mask);
				b = (b << 8) | note_row(bits + NOTE_PLANE, i, mask);
				c = (c << 8) | note_row(bits + NOTE_PLANE * 2, i, mask);
			}
			uint64_t occupied = a | b | c;
			uint8_t v = 0;
			if (occupied) {
				unsigned counts[8] = {
					0, __builtin_popcountll(a & ~b & ~c),
					__builtin_popcountll(~a & b & ~c), __builtin_popcountll(a & b & ~c),
					__builtin_popcountll(~a & ~b & c), __builtin_popcountll(a & ~b & c),
					__builtin_popcountll(~a & b & c), __builtin_popcountll(a & b & c)
				};
				// Keep an isolated pen dot, even at the edge of a cell.
				unsigned area = (occupied & (occupied - 1)) ? w * (end - top) : 1;
				v = preview_mix(counts, area, x, y);
			}
			dst[y * NOTE_TW + x] = v;
		}
	}
}
#ifdef __ZEPHYR__
// Bounded direct-mapped cache, independent of the number of saved notes.
static uint8_t note_thumbs[8][NOTE_THUMB];
static atomic_t draft_draws, draft_hits, draft_us;

static K_SEM_DEFINE(note_job, 0, 1);
static uint8_t note_buf[NOTE_LEN];
static unsigned note_slot;
static atomic_t note_result, note_saves, note_restores;
static void note_writer(void *a, void *b, void *c)
{
	for (;;) {
		k_sem_take(&note_job, K_FOREVER);
		BITMAP_LOCK();
        int rc = canvas_save(note_slot,note_buf);
        BITMAP_UNLOCK();
        if (!rc) memcpy(baseline,note_buf,NOTE_LEN);
		atomic_set(&note_result, rc);
		thumb_valid &= ~(1u<<note_slot);
        if (!rc) atomic_inc(&note_saves);
		k_sem_give(&note_free);
	}
}
K_THREAD_DEFINE(znotes, 8192, note_writer, NULL, NULL, NULL, 10, 0, 0);
// Serialize with saves and reuse the idle worker buffer. Repaints of
// the same gallery reuse final panel samples and never touch eMMC.
int notes_preview(unsigned slot, uint8_t *dst)
{
	if (slot >= NOTE_SLOTS) return -EINVAL;
	k_sem_take(&note_free, K_FOREVER);
	int rc = 0;
	uint8_t *cache = note_thumbs[slot%8];
	if (!(thumb_valid & (1u << slot))) {
		thumb_valid &= ~(0x01010101u << (slot%8));
		struct note_view preview=native_view;
        BITMAP_LOCK();
        rc=canvas_read(slot,note_buf,&preview,true);
        BITMAP_UNLOCK();
		if (!rc) {
			uint32_t start = k_cycle_get_32();
			note_reduce(note_buf, cache);
			atomic_set(&draft_us, k_cyc_to_us_floor32(k_cycle_get_32() - start));
			atomic_inc(&draft_draws);
			thumb_valid |= 1u << slot;
		}
	} else {
		atomic_inc(&draft_hits);
	}
	if (!rc) memcpy(dst, cache, NOTE_THUMB);
	k_sem_give(&note_free);
	return rc;
}
int notes_open(unsigned slot, uint8_t *dst)
{
	k_sem_take(&note_free,K_FOREVER);
	BITMAP_LOCK();
    int rc=canvas_read_page(slot,dst+NOTE_TOP,&camera,true,true);
    BITMAP_UNLOCK();
    if(!rc){opened_note=slot;memcpy(baseline,dst+NOTE_TOP,NOTE_LEN);atomic_set(&note_result,0);}
	if (!rc && !blank_layer(dst + NOTE_TOP, NOTE_LEN)) atomic_inc(&note_restores);
	k_sem_give(&note_free);
	return rc;
}
static atomic_t canvas_moves;
int notes_camera(struct note_view *out){
 *out=camera;
 return (int)atomic_get(&canvas_moves);
}
// The caller flushes any dirty sheet first. Never switch camera after a
// failed write or partial read. The live ink buffer remains untouched.
int notes_move(unsigned slot,uint8_t *dst,struct note_view *next,int fx,int fy,int tx,int ty,int ratio){
 k_sem_take(&note_free,K_FOREVER);
 int rc=atomic_get(&note_result);
 if(!rc){
  if(ratio>0)*next=moved_view(camera,fx,fy,tx,ty,ratio);
  BITMAP_LOCK();
  rc=canvas_read(slot,dst+NOTE_TOP,next,false);
  BITMAP_UNLOCK();
  if(!rc){
   camera=*next;
   memcpy(baseline,dst+NOTE_TOP,NOTE_LEN);
   atomic_inc(&canvas_moves);
  }
 }
 k_sem_give(&note_free);
 return rc;
}
// Only the producer accesses the live canvas. One immutable copy crosses
// the thread boundary. Exit waits for the last write and read-back.
int notes_queue(unsigned slot, const uint8_t *src, bool flush)
{
	if (k_sem_take(&note_free, flush ? K_FOREVER : K_NO_WAIT)) return -EBUSY;
	if (src) {
        if(slot>=NOTE_SLOTS){k_sem_give(&note_free);return -EINVAL;}
		memcpy(note_buf, src + NOTE_TOP, NOTE_LEN);
		track_copy(&queued_ink,&live_ink);
		note_slot = slot;
		k_sem_give(&note_job);
		if (!flush) return 0;
		k_sem_take(&note_free,K_FOREVER);
	}
	int rc = atomic_get(&note_result);
	k_sem_give(&note_free);
	return rc;
}
#endif

#if defined(__ZEPHYR__) && defined(FERRARI_READER)
// Export only the saved slot. Do not select it, move the live camera or
// alter the undo/history state. Socket I/O starts after releasing both locks.
int web_local_row(unsigned slot,unsigned *seq,unsigned *len,char *title,unsigned *paper)
{
 if(slot>=NOTE_SLOTS)return -EINVAL;
 struct note_list list;
 BITMAP_LOCK();
 int rc=read_notes(&list);
 if(!rc){
  *seq=list.revision;
  *len=list.row[slot].bytes;
  memcpy(title,list.row[slot].label.name,46);
  *paper=current_dir.paper[slot];
  rc=!*len?0:list.row[slot].label.saved?1:2;
 }
 BITMAP_UNLOCK();
 return rc;
}
int web_local_read(unsigned slot,unsigned seq,uint8_t *dst,bool raw)
{
 if(slot>=NOTE_SLOTS)return -EINVAL;
 k_sem_take(&note_free,K_FOREVER);
 BITMAP_LOCK();
 int rc=layer_init();
 if(!rc&&seq!=current_dir.seq)rc=-ESTALE;
 int i=rc?rc:note_index(slot);
 if(i<0)rc=i;
 else if(raw){
  const struct layer_entry *e=current_dir.pages+i;
  rc=page_read(e,canvas_entry(slot)?DOC_CANVAS:DOC_NOTE,false);
  if(rc>=0){memcpy(dst,packed_layer,e->len);rc=e->len;}
 }else{
  struct note_view view=native_view;
  rc=canvas_read(slot,note_buf,&view,true);
  if(!rc)for(unsigned j=0;j<NW*NH;j++)dst[j]=ink_byte(pigment_at(note_buf,j,NOTE_PLANE));
 }
 BITMAP_UNLOCK();
 k_sem_give(&note_free);
 return rc;
}
#endif

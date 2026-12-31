// Exercise the real PDF compositor and storage with simulated media failures.
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <stdbool.h>
#include <errno.h>
#include <string.h>
#include <CommonCrypto/CommonDigest.h>
#define TRY(expr)                                                                                  \
	do {                                                                                       \
		int r_ = (expr);                                                                   \
		if (r_ < 0)                                                                        \
			return r_;                                                                 \
	} while (0)
#define FERRARI_PDF_INK
#define VW            1440
#define VH            1800
#define atomic_get(x) (*(x))
#include "../app/src/book_format.h"
static int reader_kind(void){return BOOK_PDF;}
static int rendering, view_error;
static unsigned view_page, view_index;
static uint8_t view_pixels[VW * VH], canvas[1620 * 2160], media[8 << 20];
static char opened[] = "ok";
static struct {
	unsigned n;
	struct {
		char id[64];
	} docs[1];
} db = {1, {{"id"}}};
static int fail;
static int digest(const void *p, size_t n, uint8_t out[32])
{
	return CC_SHA256(p, (CC_LONG)n, out) ? 0 : -EIO;
}
#include "../app/src/pdf_view.inc"
static struct ink_track export_track;
#include "../app/src/cloud_saved_track.inc"
static uint8_t book_data[1620 * 2160 + LAYER_RAW];
#include "../app/src/pdf_check.inc"
int annotation_io(uint32_t pos, void *buf, size_t len, bool write)
{
	assert(pos >= 8192 && pos + len <= sizeof(media));
	if (write) {
		if (fail && !--fail) {
			memcpy(media + pos, buf, 16);
			return -EIO;
		}
		memcpy(media + pos, buf, len);
	} else {
		memcpy(buf, media + pos, len);
	}
	return 0;
}
static uint8_t base[LAYER_PLANE];
static void canvas_test(void){
 static uint8_t sheet[NOTE_LEN],other[NOTE_LEN];
 // Cold boot: no gesture or previous note has supplied a valid camera yet.
 assert(!camera.step);
 assert(canvas_read(8,other,&camera,false)==-EINVAL);
 assert(!canvas_read(8,other,&camera,true));
 assert(!memcmp(&camera,&native_view,sizeof(camera)) && blank_layer(other,NOTE_LEN));
 unsigned at=997*NW+803;
 canvas_set(sheet,at,6);
 assert(!note_bitmap(8,sheet,true));
 struct note_view home=native_view;
 camera=moved_view(home,803,1181,803,1181,200);
 assert(camera.step==128);
 assert(!canvas_read(8,baseline,&camera,false));
 assert(pigment_at(baseline,at,NOTE_PLANE)==6);
 memcpy(sheet,baseline,NOTE_LEN);
 canvas_set(sheet,at,3);
 fail=1;assert(canvas_save(8,sheet)==-EIO);
 layer_bank=-1;assert(!note_bitmap(8,other,false)&&pigment_at(other,at,NOTE_PLANE)==6);
 assert(!canvas_save(8,sheet));
 layer_bank=-1;
 home=(struct note_view){0};
 assert(!canvas_read(8,other,&home,true)&&!memcmp(other,sheet,NOTE_LEN));
 for(int i=0;i<4;i++){
  camera=(struct note_view){(i&1?1:-1)*6000000LL,(i&2?1:-1)*9000000LL,64u<<i,0};
  assert(!canvas_read(8,baseline,&camera,false)&&blank_layer(baseline,NOTE_LEN));
  memcpy(sheet,baseline,NOTE_LEN);canvas_set(sheet,at,4+i);
  assert(!canvas_save(8,sheet));layer_bank=-1;
  struct note_view last=native_view;
  assert(!canvas_read(8,other,&last,true)&&!memcmp(other,sheet,NOTE_LEN));
  assert(!memcmp(&last,&camera,sizeof(last))&&notes_mask()&(1<<8));
 }
 assert(!canvas_read(8,baseline,&home,false)&&pigment_at(baseline,at,NOTE_PLANE)==3);
 camera=home;memcpy(sheet,baseline,NOTE_LEN);canvas_set(sheet,at,0);
 fail=2;assert(canvas_save(8,sheet)==-EIO);layer_bank=-1;
 assert(!canvas_read(8,other,&home,false)&&pigment_at(other,at,NOTE_PLANE)==3);
 assert(!canvas_save(8,sheet));layer_bank=-1;
 assert(!canvas_read(8,other,&home,false)&&!memcmp(other,sheet,NOTE_LEN));
 for(int i=0;i<4;i++){
  struct note_view v={(i&1?1:-1)*6000000LL,(i&2?1:-1)*9000000LL,64u<<i,0};
  assert(!canvas_read(8,other,&v,false)&&pigment_at(other,at,NOTE_PLANE)==(unsigned)(4+i));
 }
 puts("canvas: legacy, four quadrants, colors, zoom, erase, interrupted commits OK");
}
// Build v1 media directly, without calling the v3 writer.
static void legacy_test(void)
{
	static uint8_t bits[NOTE_LEN];
	struct directory d={.version=1,.seq=8};
	for(unsigned k=0;k<2;k++){
		struct layer_entry *e=&d.pages[k];
		if(k) memcpy(e->key,"ZMarkable local draft v1",24);
		else e->key[0]=42;
		bits[0]=5+k;
		e->len=layer_pack(bits,k ? NOTE_PLANE : LAYER_PLANE);
		e->pos=LAYER_START+k*8192;
		memcpy(media+e->pos,packed_layer,e->len);
		assert(!digest(packed_layer,e->len,e->hash));
	}
	assert(!directory_hash(&d,d.hash));
	memcpy(media+8192,&d,sizeof(d));
	layer_bank=-1;
	assert(!layer_load(d.pages[0].key) && layer_bits[0]==5);
	assert(!canvas_read_page(0,bits,&camera,true,true) && bits[0]==6 && live_ink.incomplete);
	// V2 labels survive migration, even if the old bank padding is nonzero.
	d.version=2;
	strcpy(d.notes[0].name,"Legacy");
	memset(d.paper,0xa5,sizeof(d.paper));
	assert(!digest(&d.version,sizeof(d)-32-32,d.hash));
	memcpy(media+8192,&d,sizeof(d));
	layer_bank=-1;
	assert(notes_paper(0,-1)==0 && !strcmp(current_dir.notes[0].name,"Legacy"));
	assert(!notes_paper(0,49));
	layer_bank=-1;
	assert(notes_paper(0,-1)==49 && !strcmp(current_dir.notes[0].name,"Legacy"));
	track_add((struct ink_sample){50,300,3,111,15,1,6,0});
	track_copy(&queued_ink,&live_ink);
	bits[1]=7;
	assert(!canvas_save(0,bits));
	layer_bank=-1;
	assert(!canvas_read_page(0,bits,&camera,true,true) && bits[0]==6 && bits[1]==7);
	assert(live_ink.incomplete && live_ink.count==1);
	assert(!layer_load(d.pages[0].key) && layer_bits[0]==5);
	layer_bits[1]=8;
	assert(!layer_store(d.pages[0].key,layer_bits));
	layer_bank=-1;
	assert(!layer_load(d.pages[0].key) && layer_bits[0]==5 && layer_bits[1]==8);
	assert(!canvas_read_page(0,bits,&camera,true,true) && bits[0]==6 && bits[1]==7);
	memset(media,0,sizeof(media));layer_bank=-1;
}
static void catalog_capacity(void)
{
	static uint8_t bits[NOTE_LEN];
	struct note_list list;
	track_reset(false);track_copy(&queued_ink,&live_ink);
	for(unsigned i=0;i<10;i++){
		bits[0]=i+1;
		assert(!note_bitmap(i,bits,true));
	}
	assert(notes_mask()==1023);
	assert(notes_action(0,current_dir.seq,NOTE_DUPLICATE,NULL,0)==-ENOSPC);
	for(unsigned i=0;i<21;i++){
		assert(!notes_action(i,current_dir.seq,NOTE_SAVE,NULL,0));
		assert(notes_action(i,current_dir.seq,NOTE_DUPLICATE,NULL,0)==(int)i+10);
		layer_bank=-1;
		assert(!notes_catalog(&list));
		assert(__builtin_popcount(list.drafts)==10 && __builtin_popcount(list.saved)==(int)i+1);
	}
	assert(notes_action(21,current_dir.seq,NOTE_SAVE,NULL,0)==-ENOSPC);
	assert(!notes_action(30,current_dir.seq,NOTE_DELETE,NULL,0));
	assert(!note_bitmap(0,bits,false)&&bits[0]==1);
	assert(!note_bitmap(30,bits,false)&&blank_layer(bits,NOTE_LEN));
	memset(media,0,sizeof(media));layer_bank=-1;
	puts("catalog: 10 drafts, 21 independent library slots, slot reuse OK");
}
static void document_test(void)
{
	static uint8_t bits[NOTE_LEN], readback[NOTE_LEN], scene[1024];
	struct ink_sample out[4];
	unsigned at=200*NW+310;
	assert(!canvas_read_page(5,bits,&camera,true,true));
	assert(!live_ink.count && !live_ink.incomplete);
	track_add((struct ink_sample){310,384,4,125,15,1,7,0});
	canvas_set(bits,at,6);
	track_copy(&queued_ink,&live_ink);
	assert(!canvas_save(5,bits));
	layer_bank=-1;
	track_reset(false);
	assert(!canvas_read_page(5,readback,&camera,true,true));
	assert(opened_points==1 && !memcmp(readback,bits,NOTE_LEN));
	camera=(struct note_view){-3000*UNIT,900*UNIT,128,0};
	assert(!canvas_read(5,baseline,&camera,false));
	memcpy(bits,baseline,NOTE_LEN);
	canvas_set(bits,at,3);
	track_add((struct ink_sample){310,384,4,125,15,1,6,0});
	track_copy(&queued_ink,&live_ink);
	for(int i=1;i<=2;i++){
		fail=i;
		assert(canvas_save(5,bits)==-EIO);
		layer_bank=-1;
		struct note_view old;
		assert(!canvas_read_page(5,readback,&old,true,true));
		assert(live_ink.count==1 && pigment_at(readback,at,NOTE_PLANE)==6);
	}
	assert(!canvas_save(5,bits));
	layer_bank=-1;
	assert(!canvas_read_page(5,readback,&camera,true,true));
	assert(opened_points==2 && !memcmp(bits,readback,NOTE_LEN));
	assert(live_ink.runs==2 && !track_export(&live_ink,out));
	assert(out[0].x>out[1].x && out[0].y<out[1].y && out[0].width*4+out[0].quarter>out[1].width*4+out[1].quarter);
	assert(scene_encode(scene,sizeof(scene),out,2,(uint8_t[16]){1})>0);
	unsigned len=canvas_entry(5)->len;
	for(unsigned j=0;j<20;j++){
		memcpy(baseline,bits,NOTE_LEN);
		canvas_set(bits,at,j%2 ? 3 : 0);
		assert(!canvas_save(5,bits) && canvas_entry(5)->len==len);
		layer_bank=-1;
		assert(!canvas_read(5,readback,&camera,true)&&!memcmp(bits,readback,NOTE_LEN));
	}
	struct note_view orig=native_view;
	assert(!canvas_read(5,readback,&orig,false)&&pigment_at(readback,at,NOTE_PLANE)==6);
	// Directory updates must never turn a failed move into a missing draft.
	struct note_list list;
	assert(!notes_catalog(&list) && list.drafts==32 && !list.saved);
	assert(!notes_action(5,list.revision,NOTE_RENAME,"Test sheet",10));
	assert(notes_action(5,list.revision,NOTE_DELETE,NULL,0)==-ESTALE);
	assert(!notes_action(5,current_dir.seq,NOTE_PIN,NULL,0));
	fail=1;
	assert(notes_action(5,current_dir.seq,NOTE_SAVE,NULL,0)==-EIO);
	layer_bank=-1;
	assert(!notes_catalog(&list) && list.drafts==32 && !list.saved);
	assert(list.row[5].label.pinned && !strcmp(list.row[5].label.name,"Test sheet"));
	assert(notes_paper(5,-1)==0 && !notes_paper(5,49));
	fail=1;
	assert(notes_paper(5,61)==-EIO);
	layer_bank=-1;
	assert(notes_paper(5,-1)==49);
	int copy=notes_action(5,current_dir.seq,NOTE_DUPLICATE,NULL,0);
	assert(copy==0 && notes_mask()==33 && notes_paper(0,-1)==49);
	assert(!canvas_read_page(0,readback,&camera,true,true));
	assert(!memcmp(bits,readback,NOTE_LEN) && live_ink.count==2);
	assert(!notes_action(0,current_dir.seq,NOTE_DELETE,NULL,0));
	assert(notes_paper(0,-1)==0 && notes_paper(5,-1)==49);
	assert(!notes_paper(0,78));
	layer_bank=-1;
	assert(notes_paper(0,-1)==78 && notes_mask()==33);
	assert(!note_bitmap(0,readback,false) && blank_layer(readback,NOTE_LEN));
	assert(!notes_action(0,current_dir.seq,NOTE_DELETE,NULL,0));
	assert(saved_track(5,current_dir.seq)==-EPERM);
 assert(!notes_action(5,current_dir.seq,NOTE_SAVE,NULL,0));
 assert(saved_track(5,current_dir.seq-1)==-ESTALE);
 assert(!saved_track(5,current_dir.seq)&&export_track.count==2&&export_track.runs==2);
	layer_bank=-1;
	assert(!notes_catalog(&list) && list.saved==32 && list.drafts==0);
	assert(notes_action(5,list.revision,NOTE_DELETE,NULL,0)==-EPERM);
	assert(!canvas_read_page(5,readback,&camera,true,true));
	assert(!memcmp(bits,readback,NOTE_LEN) && live_ink.count==2);
	puts("catalog: stale delete, torn move, rename, pin, copy, delete, save, reopen OK");
	// The production reader must still accept old, unwrapped media.
	struct layer_entry *e=canvas_entry(5);
	e->len-=page_bytes(&queued_ink);
	e->pos=page_offset(e);
	assert(!digest(media+e->pos,e->len,e->hash));
	assert(!canvas_read_page(5,readback,&camera,true,true));
	assert(live_ink.incomplete && track_export(&live_ink,out)==-ENOTSUP);
	assert(!memcmp(bits,readback,NOTE_LEN));
	track_reset(false);track_copy(&queued_ink,&live_ink);
	memset(media,0,sizeof(media));layer_bank=-1;
	camera=(struct note_view){0};
	puts("document v3: interruption, reload, geometry, scene, compaction, legacy OK");
}
#define MAX_INDEX (512*1024)
static uint8_t buf[MAX_INDEX];
#include "../app/src/cloud_ink_pdf.inc"
int main(void)
{
 paint_at(layer_bits,0,6);paint_at(layer_bits,1440*1800-1,7);
 int length=ink_pdf();assert(length>0&&length<MAX_INDEX);
 FILE *pdf=fopen("build/desk/ink-only.pdf","wb");assert(pdf&&fwrite(buf,1,length,pdf)==(size_t)length);fclose(pdf);
 memset(layer_bits,0,sizeof(layer_bits));
	catalog_capacity();
	legacy_test();
	document_test();
	assert(check_pdf_layer(3) == -EBADMSG);
	assert(!check_pdf_layer(2));
	assert(check_pdf_layer(2) == -EEXIST);
	assert(!check_pdf_layer(3));
	assert(!check_pdf_layer(4));
	assert(check_pdf_layer(3) == -EBADMSG);
	memset(view_pixels, 0, sizeof(view_pixels));
	layer_commits = 0;
	int at = 200 * 1620 + 112;
	view_pixels[20 * VW + 22] = 255;
	load_pdf_layer();
	assert(pdf_status() == 1);
	assert(!pdf_begin(canvas, base) && canvas[at] == 255 && !canvas[at + 1]);
	assert(!pdf_changed(canvas));
	// Capture a mark outside the zoomed viewport and a second one inside it.
	canvas[at + 1] = 255;
	assert(pdf_changed(canvas) == 1);
	page_zoom(canvas, base, 200, 600, 700);
	assert(pdf_changed(canvas) == 1);
	canvas[250 * 1620 + 124] = 255;
	page_zoom(canvas, base, 100, 0, 0);
	assert(canvas[(180 + 735) * 1620 + 90 + 617] == 255);
	assert(canvas[at + 1] == 255);
	canvas[(180 + 735) * 1620 + 90 + 617] = 0;
	assert(!pdf_finish(canvas) && layer_commits == 1);
    assert(!pdf_begin(canvas, base));
    canvas[at+1]=0;
    canvas[at+2]=255;
    assert(pdf_changed(canvas));
    assert(!pdf_finish(NULL) && layer_commits == 1);
    assert(!pdf_begin(canvas,base) && canvas[at+1] && !canvas[at+2]);
    assert(!pdf_changed(canvas) && !pdf_finish(NULL));
	for (int fault = 1; fault <= 2; fault++) {
		layer_bank = -1;
		load_pdf_layer();
		assert(pdf_status() == 1);
		assert(!pdf_begin(canvas, base) && canvas[at + 1] && !canvas[at + 2]);
		canvas[at + 2] = 255;
		fail = fault;
		assert(pdf_finish(canvas) == -EIO && editing);
		assert(!pdf_finish(NULL));
	}
	layer_bank = -1;
	load_pdf_layer();
	assert(!pdf_begin(canvas, base) && canvas[at + 1] && !canvas[at + 2]);
	assert(!pdf_finish(canvas));
	view_page++;
	load_pdf_layer();
	assert(!pdf_begin(canvas, base) && !canvas[at + 1]);
	assert(!pdf_finish(canvas));
	view_page--;
	book_hash[1]++;
	load_pdf_layer();
	assert(!pdf_begin(canvas, base) && !canvas[at + 1]);
	assert(!pdf_finish(canvas));
	book_hash[1]--;
	load_pdf_layer();
	assert(!pdf_begin(canvas, base) && canvas[at + 1]);
	canvas[at + 1] = 0;
	assert(!pdf_finish(canvas));
	layer_bank = -1;
	load_pdf_layer();
	assert(!pdf_begin(canvas, base) && !canvas[at + 1] && canvas[at]);
	canvas[at + 4] = 255;
	assert(!pdf_finish(canvas));
	
 assert(!pdf_begin(canvas,base));
 for(int k=0;k<6;k++)canvas[at+6+k]=241+k;
 assert(!pdf_finish(canvas));
 layer_bank=-1;load_pdf_layer();
 assert(!pdf_begin(canvas,base));
 for(int k=0;k<6;k++)assert(canvas[at+6+k]==241+k);
 page_zoom(canvas,base,200,0,0);
 assert(canvas[220*1620+90+56]==241);
 assert(!pdf_changed(canvas)&&!pdf_finish(canvas));
 // Separate note records survive a cold index reload and failed replacement.
	static uint8_t note[NOTE_LEN], restored[NOTE_LEN];
	static uint8_t mini[NOTE_THUMB];
 note[0]=1;note[NOTE_PLANE-1]=128;
 note_reduce(note,mini);
 assert(mini[0] && mini[NOTE_THUMB-1] && !mini[1] && !mini[NOTE_THUMB-2]);
 memset(note,0,sizeof(note));
 for(unsigned i=0;i<NOTE_PLANE*8;i++){
   unsigned x=i%1620,y=i/1620;
   if((!(x&1)&&!(y&1))||((x&3)==1&&(y&3)==1)){
    note[NOTE_PLANE+i/8]|=1u<<(i&7);
    note[2*NOTE_PLANE+i/8]|=1u<<(i&7);
   }
 }
 note_reduce(note,mini);
 unsigned red=0;
 for(unsigned i=0;i<NOTE_THUMB;i++){assert(mini[i]==0||mini[i]==245);red+=mini[i]==245;}
 printf("Drafts red coverage %u / %u\n",red,NOTE_THUMB);
 assert(red*1000/NOTE_THUMB>=302 && red*1000/NOTE_THUMB<=323);
 memset(note,0,sizeof(note));
 for(unsigned k=0;k<NOTE_LEN;k+=2) note[k]=0xaa;
	assert(!note_bitmap(0,note,true));
	note[99]=42;
	assert(!note_bitmap(9,note,true));
	assert(notes_mask()==513 && note_bitmap(NOTE_SLOTS,note,true)==-EINVAL);
	fail=1;
	assert(note_bitmap(0,note,true)==-EIO);
	layer_bank=-1;
	assert(!note_bitmap(9,restored,false) && !memcmp(note,restored,NOTE_LEN));
	note[99]=0;
	assert(!note_bitmap(0,restored,false) && !memcmp(note,restored,NOTE_LEN));
	memset(note,0,sizeof(note));
	assert(!note_bitmap(0,note,true) && notes_mask()==513);
	assert(!notes_action(0,current_dir.seq,NOTE_DELETE,NULL,0) && notes_mask()==512);
	assert(!notes_action(9,current_dir.seq,NOTE_DELETE,NULL,0) && notes_mask()==0);
	// Read an actual single-plane record with the new reader, then
    // replace it with a colour record and verify both high planes.
    note[0] = 1;
    assert(!note_bitmap(2,note,true));
    layer_bank = -1;
    memset(restored,0xff,sizeof(restored));
    assert(!note_bitmap(2,restored,false) && !memcmp(note,restored,sizeof(note)));
    note[NOTE_PLANE] = 2;
    note[NOTE_PLANE*2] = 4;
    assert(!note_bitmap(2,note,true));
    layer_bank = -1;
    assert(!note_bitmap(2,restored,false) && !memcmp(note,restored,sizeof(note)));
    assert(pigment_at(restored,1,NOTE_PLANE)==2);
    assert(pigment_at(restored,2,NOTE_PLANE)==4);
    memset(note,0,sizeof(note));
    assert(!note_bitmap(2,note,true));
    assert(!notes_action(2,current_dir.seq,NOTE_DELETE,NULL,0));
    // Worst alternating literals and zeros, then exhaust free space.
	for (unsigned i = 0; i < LAYER_RAW; i++) {
		edit_bits[i] = (i & 1) ? 17 : 0;
	}
	uint8_t test_key[32] = {0};
	for (int n = 1; n < 32; n++) {
		test_key[0] = n;
		int rc = layer_store(test_key, edit_bits);
		if (rc == -ENOSPC) {
			assert(n > 1);
			break;
		}
		assert(rc == 0 && n < 31);
		layer_bank = -1;
		assert(!layer_load(test_key) && !memcmp(layer_bits, edit_bits, LAYER_RAW));
	}
	layer_bank = -1;
	load_pdf_layer();
	assert(pdf_status() == 1 && layer_bits[(20 * VW + 26) / 8] != 0);
	canvas_test();
 media[current_dir.pages[0].pos] ^= 1;
	load_pdf_layer();
	assert(pdf_status() == -EBADMSG);
	assert(view_pixels[20 * VW + 22] == 255 && view_pixels[20 * VW + 23] == 0);
}

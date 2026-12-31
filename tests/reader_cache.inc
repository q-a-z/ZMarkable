// Same object store and page worker as firmware. The PDF decoder is a spy:
// verify whether it is called and what bytes cross the boundary.
#define ARRAY_SIZE(x) (sizeof(x)/sizeof((x)[0]))
#define k_msleep(ms) ((void)(ms))
#define k_cycle_get_32() 1u
#define k_cyc_to_us_floor32(t) (t)
#define k_uptime_get_32() 2u
#include "../app/src/reader_availability.h"
static int verify_local_object(uint32_t at, uint32_t n,const uint8_t *key) {
	uint8_t hash[32];
	return digest(media+at,n,hash) || memcmp(hash,key,32) ? -EBADMSG : 0;
}
#include "../app/src/cloud_view.inc"

static unsigned decoded;
void close_book(void) {}
int render_book(const uint8_t *src, int (*read_fn)(size_t,uint8_t*,size_t), size_t len, int epub, int page, int *pages, uint8_t *dst,
                int w, int h)
{
	if (len > (16u<<20)) {
		uint8_t tail[2];
		assert(read_fn && read_fn(len-1,tail,2)==-ERANGE);
		assert(!read_fn(len-2,tail,2) && tail[0]==17 && tail[1]==42);
	} else {
		assert(!read_fn && len==4 && !memcmp(src,"test",4) && epub==BOOK_PDF && !page);
	}
	memset(dst,255,w*h);
	*pages=1;
	decoded++;
	return 0;
}
static void run_page(void)
{
	assert(op==11 && busy && rendering);
	finish_page();
	op=0;
	busy=rendering=0;
}
static void reader_cache_test(void)
{
	static uint8_t dst[1620*2160];
	work=(struct catalog){.n=1,.tail=START,.seq=5};
	struct doc *d=work.docs;
	strcpy(d->id,"book");
	d->partial=1;
	struct entry e={.name="book.pdf",.size=4};
	uint8_t key[32];
	assert(!digest("test",4,key));
	hexstr(key,e.hash);
	assert(!tree(&e,1,d->local));
	int n=encode_index((char *)buf,2048,false,&e,1,3);
	assert(n>0 && !object_write(d->local,n));
	db=work;
	int fmt;
	assert(document_index(d->local,false,&fmt)==1);
	offline_body[0]=missing_body(d,1);
	assert(offline_body[0]==BODY_BOOK_MISSING);
	indexed_ready=true;indexed_seq=db.seq;
	char title[96];
	assert(cloud_row(0,title) & 64);
	assert(!cloud_thumbnail(0,0,dst) && !busy && thumb_skips==1 && !decoded);
	// A stale snapshot cannot suppress a new render. A real failure remains observable.
	indexed_seq--;
	assert(!(cloud_row(0,title) & 64));
	assert(!cloud_thumbnail(0,0,dst));run_page();
	assert(last_thumb_rc==-ENOENT && !reader_opens && !decoded && missing_book==1);
	assert(!cloud_thumbnail(0,0,dst) && !busy);
	assert(!cloud_open_page(0,0));run_page();
	assert(cloud_paint_page(0,0,dst)==-ENOENT && last_reader_rc==-ENOENT);
	memcpy(buf,"test",4);
	assert(!object_write(e.hash,4));
	work.seq++;
	db=work;
	assert(document_index(d->local,false,&fmt)==1);
	offline_body[0]=missing_body(d,1);
	indexed_seq=db.seq;
	assert(!offline_body[0] && db.docs[0].partial);
	assert((cloud_row(0,title) & 66)==2);
	assert(!cloud_thumbnail(0,0,dst));run_page();
	assert(last_thumb_rc==0 && last_reader_rc==-ENOENT && decoded==1);
	assert(cloud_thumbnail(0,0,dst) && cloud_paint_page(0,0,dst)==-ESTALE);
	assert(!cloud_open_page(0,0));run_page();
	assert(cloud_paint_page(0,0,dst)==1 && last_reader_rc==0 && decoded==2);
	strcpy(files[0].name,"book/01234567-1234-1234-1234-123456789012.rm");
	assert(manifest_kind(d,1)==2);
	assert(!missing_body(d,1));
	files[1]=files[0];
	memset(files[0].hash,'a',64);
	assert(missing_body(d,1)==BODY_INK_MISSING && !missing_body(d,2));
	const char *formats[]={"book.FB2","book.fb2.ZIP","book.txt","book.mobi","book.htm","book.cbz","book.djvu"};
	for (unsigned j=0;j<ARRAY_SIZE(formats);j++) {
		strcpy(files[0].name,formats[j]);
		assert(manifest_kind(d,2)==5+j && missing_body(d,2)==BODY_BOOK_MISSING);
	}
	assert(!book_member("book","book/other.fb2") && !book_member("book","book.pdf.exe"));
	strcpy(files[0].name,"book.epub");
	assert(missing_body(d,2)==BODY_BOOK_MISSING && manifest_kind(d,2)==4);
	strcpy(files[0].name,"book.pdf");
	assert(manifest_kind(d,2)==3);

	// Publish a large immutable body and ensure the renderer only sees it after validation.
	e.size=(17u<<20)+3;
	uint32_t at=work.tail;
	assert(at+e.size<sizeof(media));
	memset(media+at,0,e.size);
	media[at+e.size-2]=17;
	media[at+e.size-1]=42;
	assert(!digest(media+at,e.size,key));
	hexstr(key,e.hash);
	struct object *o=work.obj+work.used++;
	memcpy(o->hash,key,32);
	o->off=at; o->len=e.size;
	work.tail+=e.size;
	assert(!tree(&e,1,d->local));
	n=encode_index((char *)buf,2048,false,&e,1,3);
	assert(n>0 && !object_write(d->local,n));
	db=work;
	media[at+e.size-1]^=1;
	assert(render_local()==-EBADMSG && decoded==2);
	media[at+e.size-1]^=1;
	assert(!render_local() && decoded==3 && !cache_hit);
	assert(!render_local() && decoded==4 && cache_hit);
}

#define TEST_MEDIA_SIZE (24u << 20)
#define END TEST_MEDIA_SIZE
#include "cloud_fixture.h"
#include "../app/src/rm_preview.h"
#include <errno.h>
#include <stdio.h>
#define HTTP_POST 2
#define HTTP_PUT            1
#define atomic_get(x)       (*(x))
#define atomic_cas(p, a, b) __sync_bool_compare_and_swap(p, a, b)
#define k_sem_give(x)       ((void)0)
static bool read_only, pull_all;
static int paired = 1, busy;
static int64_t gen = 1;
static int puts_done, commits, race;
static char current[65], user[8];
static struct {
	char h[65];
	uint8_t raw[2048];
	size_t len;
} objects[90];
static int total;
static void progress(int i, int n)
{
	(void)i;
	(void)n;
}
static void step(int n)
{
	(void)n;
}
static int get_root(char h[65], int64_t *v)
{
	strcpy(h, current);
	*v = gen;
	return 0;
}
static void add(const char *h, const void *data, size_t len)
{
	assert(total < 90 && len <= 2048);
	strcpy(objects[total].h, h);
	memcpy(objects[total].raw, data, len);
	objects[total++].len = len;
}
static int request(int method, const char *url, const char *token, const void *payload, size_t len,
		   bool json, void *out, size_t cap)
{
	assert(token == user);
	if (!strcmp(url, "/sync/v3/root")) {
		assert(method == HTTP_PUT && json);
		if (race) {
			return -ESTALE;
		}
		char next[65];
		long long generation;
		assert(sscanf(payload, "{\"hash\":\"%64[a-f0-9]\",\"generation\":%lld", next,
			      &generation) == 2 &&
		       generation == gen);
		strcpy(current, next);
		gen++;
		commits++;
		return 0;
	}
	assert(!strncmp(url, "/sync/v3/files/", 15));
	const char *h = url + 15;
	if (method == HTTP_PUT) {
		add(h, payload, len);
		puts_done++;
		return 0;
	}
	for (int i = 0; i < total; i++) {
		if (!strcmp(h, objects[i].h)) {
			assert(cap >= objects[i].len);
			memcpy(out, objects[i].raw, objects[i].len);
			return (int)objects[i].len;
		}
	}
	return -ENOENT;
}
#include "../app/src/cloud_store.inc"
// Stand-in for Zephyr JSON decoding only.
static int metadata(struct doc *d, int len)
{
	assert(len > 0);
	d->pinned = strstr((char *)buf, "\"pinned\":true") != NULL;
	return 0;
}
static void stream_pause(void)
{
}
#include "../app/src/cloud_chunks.h"
static int stream_object(const struct entry *e)
{
	(void)e;
	return -ENOSPC;
}
static void chunks(void)
{
	static uint8_t src[MAX_INDEX + 139];
	for (size_t i = 0; i < sizeof(src); i++) {
		src[i] = (uint8_t)(i % 239);
	}
	stream_pos = START;
	for (size_t i = 0; i < sizeof(src); i += 1443) {
		assert(!stream_chunk(src + i, MIN(sizeof(src) - i, 1443), false));
	}
	assert(!stream_chunk(NULL, 0, true) && !memcmp(media + START, src, sizeof(src)));
	assert(stream_pos == START + sizeof(src) && !stream_fill);
	stream_pos = 0;
	assert(stream_chunk(src, 1, false) == -EPERM);
}
#include <time.h>
#include "../app/src/workspace.inc"
#define FERRARI_CLOUD_ALT
#define FERRARI_CLOUD_READ_ONLY
static bool fail_policy;
static int primary_io(uint32_t pos,void *data,size_t size,bool write){
 if(fail_policy&&write)return -ETIMEDOUT;
 return cloud_io(pos,data,size,write);
}
#define atomic_t int
#define atomic_inc(p) (++*(p))
#define atomic_clear(p) (*(p)=0)
static int revision,status,done_docs;
static int64_t k_uptime_get(void){return 1234;}
static bool cloud_online(void){return true;}
int sync_sleeping(void){return 0;}
static bool alternate;
static char alt_binding[16];
static const char primary_binding[]=CLOUD_BINDING,primary_host[]="example.test";
static const char *endpoint=primary_host;
static bool member(const struct doc *,const char *,const char *);
#include "../app/src/cloud_policy.inc"
#include "../app/src/cloud_sync.inc"
#include "../app/src/cloud_edit.inc"
#include <time.h>
static int set_clock(void)
{
	return 0;
}
static int make_uuid(char out[37])
{
	static int n;
	snprintf(out, 37, "00000000-0000-4000-8000-%012d", ++n);
	return 0;
}
static int sys_csrand_get(void *p, size_t n)
{
	memset(p, 1, n);
	return 0;
}
#include "../app/src/cloud_note.inc"

#include "../app/src/cloud_browser.inc"
static void server(const char *page)
{
	struct entry parts[2] = {{.name = "note.metadata"}, {.name = "note/page.rm"}};
	const char *payloads[] = {"{\"pinned\":false,\"other\":7}", page};
	uint8_t bytes[32];
	for (int i = 0; i < 2; i++) {
		parts[i].size = strlen(payloads[i]);
		assert(!digest(payloads[i], parts[i].size, bytes));
		hexstr(bytes, parts[i].hash);
		add(parts[i].hash, payloads[i], parts[i].size);
	}
	struct entry doc = {.name = "note", .count = 2, .size = parts[0].size + parts[1].size};
	assert(!tree(parts, 2, doc.hash));
	int len = encode_index((char *)buf, 2048, false, parts, 2, 3);
	assert(len > 0);
	add(doc.hash, buf, len);
	assert(!tree(&doc, 1, current));
	len = encode_index((char *)buf, 2048, true, &doc, 1, 4);
	assert(len > 0);
	add(current, buf, len);
	gen++;
}
// Exercise the exact publication boundary with a failing second lookup.
static uint32_t sizes[DOCS];
static int failed_row, lookups;
static int describe(struct doc *d,uint32_t *kind,uint32_t *parent,uint32_t *bytes,uint8_t *missing){
 *missing=0;
 lookups++;
 if(d-work.docs==failed_row)return -ETIMEDOUT;
 *kind=3;*parent=1;*bytes=42;return 0;
}
#include "../app/src/catalog_snapshot.inc"
static void snapshot_test(void){
 db.n=2;db.seq=1;failed_row=-1;
 assert(!catalog() && kinds[1]==3 && sizes[0]==42 && parents[0]==1);
 failed_row=1;assert(!catalog()&&lookups==2);
 db.seq++;assert(catalog()==-ETIMEDOUT && lookups==4);
 assert(kinds[1]==3 && parents[1]==1 && sizes[1]==42 && indexed_seq==1);
 failed_row=-1;assert(!catalog()&&indexed_seq==2);
 memset(kinds,0,sizeof(kinds));
}
#include "reader_cache.inc"
int main(void)
{
 snapshot_test();
	assert(!load_library());
	memset(parents,255,sizeof(parents));
 assert(!policy_load());
 assert(read_request(HTTP_GET,"/sync/v3/root",0));
 assert(read_request(HTTP_POST,"/token/json/2/user/new",0));
 assert(!read_request(HTTP_POST,"/token/json/2/device/new",1));
 assert(!read_request(HTTP_PUT,"/sync/v3/root",0));
 assert(sync_set(17,1,"bad@host.test",13)==-EINVAL);
 assert(sync_set(17,1,"a.b/123",7)==-EINVAL);
 assert(sync_set(17,1,"host.test",9)==0);
 assert(sync_set(17,1,"evil.test",9)==-EPERM);
 assert(!sync_set(17,0,NULL,0));
 assert(!sync_set(1,2,NULL,0));
 assert(!auto_due());
 next_auto=0;assert(auto_due());
 assert(!sync_set(8,2,NULL,0));next_auto=0;sync_power(24);assert(!auto_due());sync_power(26);assert(auto_due());
 fail_policy=true;automatic=true;done_docs=17;
 assert(record_result(-EIO)==-ETIMEDOUT&&history_pending);
 assert(PROFILE.log[0].result==-EIO&&PROFILE.log[0].done==(65536+17));
 next_auto=0;assert(!auto_due());
 fail_policy=false;assert(!flush_history()&&!history_pending);
 assert(!PROFILE.log[1].when&&auto_due());
 automatic=false;
 assert(!sync_set(0,1,NULL,0));
 memset(&prefs_sync,0,sizeof(prefs_sync));assert(!policy_load()&&OPT(0)&&OPT(1)==2);
 int32_t state[54]={0};char host[96];sync_state(state,host,-1);assert(state[19]&&state[29]==-EIO&&!strcmp(host,primary_host));
 media[POLICY_POS(prefs_sync.seq%2)+513]^=1;
 memset(&prefs_sync,0,sizeof(prefs_sync));assert(!policy_load()&&!OPT(0)&&OPT(1)==2);
 assert(!sync_set(19,0,NULL,0));
 server("first");
 cancel_sync=1;assert(sync_library()==-ECANCELED&&!db.n);cancel_sync=0;
 assert(!sync_set(6,1,NULL,0));assert(!sync_library()&&db.docs[0].partial);
 assert(!sync_set(6,0,NULL,0));
	assert(!sync_library() && entries == 1 && !commits);
	assert(!edit_document(0, 1) && db.docs[0].pinned);
	assert(!sync_set(16,0,NULL,0));assert(!sync_library()&&!puts_done&&strcmp(db.docs[0].local,db.docs[0].base));
 assert(!sync_set(16,0,NULL,0));server("second");
	assert(sync_library() == -EEXIST && db.docs[0].conflict && !puts_done);
	assert(!load_library() && db.docs[0].conflict);
	assert(!edit_document(0, 3) && db.docs[0].pinned);
	read_only = true;
	pull_all = true;
	assert(!sync_library() && !puts_done && checked_parts && largest_part);
	assert(db.docs[0].pinned && strcmp(db.docs[0].local,db.docs[0].base));
	pull_all = false;
	assert(!sync_library() && !puts_done);
	read_only = false;
	race = 1;
	assert(sync_library() == -ESTALE && !commits);
	race = 0;
	assert(!sync_library() && commits == 1);
	assert(!sync_library() && commits == 1);
	memset(media, 0, sizeof(media));
	assert(!load_library() && !sync_library());
	assert(db.docs[0].pinned);
	work = db;
	int fmt;
	assert(document_index(db.docs[0].local, false, &fmt) == 2);
	assert(object_read(files[1].hash, false, false) == 6 && !memcmp(buf, "second", 6));
	assert(object_read(files[0].hash, false, false) > 0 && strstr((char *)buf, "\"other\":7"));
	assert(!strcmp(db.docs[0].local, db.docs[0].base));

	cloud_point(810, 500, 4, 512, 0, 1, 0);
	cloud_point(850, 505, 6, 1024, 0, 0, 0);
	cloud_point(860, 510, 9, 2048, 1, 1, 7);
	cloud_history(0);
	assert(live_ink.count == 2);cloud_history(0);assert(live_ink.count==0);cloud_history(1);assert(live_ink.count==2);
	cloud_history(1);
	assert(live_ink.count == 3);
	track_copy(&export_track,&live_ink);assert(!make_note());
	assert(db.n == 2 && !db.docs[1].base[0]);
	assert(!sync_library() && commits == 2);
	assert(!sync_library() && commits == 2);
	memset(media, 0, sizeof(media));
	assert(!load_library() && !sync_library());
	assert(db.n == 2 && !memcmp(db.docs[0].id, "0000", 4));
	work = db;
	assert(document_index(db.docs[0].local, false, &fmt) == 4);
	int n = object_read(files[3].hash, false, false);
	assert(n > 0 && !memcmp(buf, "reMarkable .lines file, version=6", 33));
	FILE *f = fopen("build/desk/roundtrip.rm", "wb");
	assert(f && fwrite(buf, 1, n, f) == (size_t)n);
	fclose(f);
	static uint8_t pixels[1440 * 1800];
	assert(!rm_preview(buf, n, pixels, 1440, 1800));
	assert(memchr(pixels, 255, sizeof(pixels)) && memchr(pixels,245,sizeof(pixels)));
	assert(rm_preview(buf, n - 1, pixels, 1440, 1800) < 0);

	memset(parents, 255, sizeof(parents));
	pending.dest = UINT32_MAX;
	strcpy(pending.name, "Archive");
	assert(!file_operation(0, NEW_FOLDER) && db.n == 3);
	kinds[2] = 1;
	pending.dest = 2;
	assert(file_operation(2, MOVE) == -EINVAL);
	assert(!file_operation(0, MOVE));
	parents[0] = 2;
	strcpy(pending.name, "Title");
	assert(!file_operation(0, RENAME) && !strcmp(db.docs[0].title, "Title"));
	assert(file_operation(0, COPY_FILE) == -EEXIST);
	strcpy(pending.name, "Duplicate");
	assert(!file_operation(0, COPY_FILE) && db.n == 4);
	assert(strcmp(db.docs[3].id, db.docs[0].id));
	assert(file_operation(0, HIDE) == -EBUSY);
	assert(!sync_library() && commits == 3);
	assert(!file_operation(0, HIDE) && !load_library() && db.docs[0].hidden);
	assert(!file_operation(0, RESTORE) && !db.docs[0].hidden);
	assert(!sync_library() && commits == 3);
	work = db;
	assert(document_index(db.docs[3].local, false, &fmt) == 4);
	assert(object_read(files[1].hash, false, false) > 0 && strstr((char *)buf, "Duplicate") &&
	       strstr((char *)buf, db.docs[2].id));
	assert(object_read(files[3].hash, false, false) == n);
	batch[0] = 9;
	db.docs[3].partial = 1;
	pending.dest = UINT32_MAX;
	unsigned seq = db.seq;
	assert(file_operation(UINT32_MAX, MOVE) == -EBUSY && db.seq == seq);
	db.docs[3].partial = 0;
	assert(!file_operation(UINT32_MAX, HIDE) && db.seq == seq + 1);
	assert(!load_library() && db.docs[0].hidden && db.docs[3].hidden && !db.docs[2].hidden);
	assert(!file_operation(UINT32_MAX, RESTORE) && !db.docs[0].hidden && !db.docs[3].hidden);
	chunks();
 reader_cache_test();
}

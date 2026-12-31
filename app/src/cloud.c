// Direct application-layer client. Only the worker handles the device bearer.
#include "cloud_config.h"
#include "ferrari.h"
#include "preferences.h"
#include <errno.h>
#include <psa/crypto.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <zephyr/data/json.h>
#include <zephyr/kernel.h>
#include <zephyr/net/http/client.h>
#include <zephyr/net/socket.h>
#include <zephyr/net/tls_credentials.h>
#include <zephyr/random/random.h>
#include <zephyr/shell/shell.h>
#include <zephyr/sys/clock.h>
extern int cloud_token(char *, size_t, bool);
extern int cloud_io(uint32_t, void *, size_t, bool);
extern bool cloud_online(void);
static atomic_t done_docs, total_docs;
static bool read_only;
static atomic_t phase, error, status, paired, revision, busy, entries;
bool launcher_reserve(bool take)
{
 if(take)return atomic_cas(&busy,0,1);
 atomic_clear(&busy);
 return true;
}
static K_SEM_DEFINE(trigger, 0, 1);
static char code[17], device[1008], user[4096], auth[4140];
static uint8_t rx[8192];
static void clear(void *ptr, size_t len)
{
	volatile unsigned char *p = ptr;
	while (len--) {
		*p++ = 0;
	}
}
void cloud_progress(int32_t *p)
{
	p[0] = atomic_get(&done_docs);
	p[1] = atomic_get(&total_docs);
}
static void progress(int i, int n)
{
	atomic_set(&done_docs, i);
	atomic_set(&total_docs, n);
	if (!(i % 5) || i == n) {
		atomic_inc(&revision);
	}
}
static void step(int n)
{
	atomic_set(&phase, n);
	atomic_inc(&revision);
}
unsigned cloud_revision(void)
{
	return atomic_get(&revision);
}
void cloud_info(int32_t *p)
{
	p[0] = atomic_get(&phase);
	p[1] = atomic_get(&error);
	p[2] = atomic_get(&status);
	p[3] = atomic_get(&paired);
	p[4] = atomic_get(&entries);
	p[5] = atomic_get(&busy);
}
static int set_clock(void)
{
	static uintptr_t rtc;
	if (!rtc) {
		rtc = ferrari_map_device(0x30370000, 4096);
	}
	uint64_t ticks = 0;
	for (int i = 0; i < 8; i++) {
		uint64_t t =
			((uint64_t)(sys_read32(rtc + 0x50) & 32767) << 32) | sys_read32(rtc + 0x54);
		if (t - ticks <= 32 && (t >> 15) > 1704067200) {
			struct timespec ts = {.tv_sec = t >> 15};
			if (sys_clock_settime(SYS_CLOCK_REALTIME, &ts)) {
				return -EIO;
			}
			time_t now = time(NULL);
			return (now >= ts.tv_sec && now <= ts.tv_sec + 1) ? 0 : -ETIME;
		}
		ticks = t;
	}
	return -ETIME;
}
#ifdef ZM_OWNER_PROFILE
#define primary_host zm_owner.host
#define primary_binding zm_owner.binding
#else
static const char primary_host[] = CLOUD_HOST;
static const char primary_binding[] = CLOUD_BINDING;
#endif
static const char *endpoint = primary_host;
static bool alternate;
char alt_binding[16];
static int primary_io(uint32_t pos,void *data,size_t size,bool write)
{
 return cloud_io(pos,data,size,write);
}
#ifdef FERRARI_CLOUD_ALT
extern int alt_io(uint32_t,void *,size_t,bool);
extern int alt_token(char *,size_t,bool);
#define cloud_io(...) (alternate ? alt_io(__VA_ARGS__) : primary_io(__VA_ARGS__))
#define cloud_token(...) (alternate ? alt_token(__VA_ARGS__) : cloud_token(__VA_ARGS__))
#endif
#undef CLOUD_HOST
#undef CLOUD_BINDING
#define CLOUD_HOST endpoint
#define CLOUD_BINDING (alternate ? alt_binding : primary_binding)
#include "library_span.h"
#define END (alternate ? 2097152u : LIB_BYTES)
static int dial(void)
{
	if (!endpoint[0]) return -ENOTCONN;
	struct zsock_addrinfo *addr,
		hints = {.ai_family = NET_AF_INET, .ai_socktype = NET_SOCK_STREAM};
	if (zsock_getaddrinfo(CLOUD_HOST, "443", &hints, &addr)) {
		return -EHOSTUNREACH;
	}
	int fd = zsock_socket(NET_AF_INET, NET_SOCK_STREAM, NET_IPPROTO_TLS_1_2);
	int rc = 0;
	const sec_tag_t tag = 77;
	int required = ZSOCK_TLS_PEER_VERIFY_REQUIRED;
	if (fd < 0 ||
	    zsock_setsockopt(fd, ZSOCK_SOL_TLS, ZSOCK_TLS_SEC_TAG_LIST, &tag, sizeof(tag)) ||
	    zsock_setsockopt(fd, ZSOCK_SOL_TLS, ZSOCK_TLS_PEER_VERIFY, &required,
			     sizeof(required)) ||
	    zsock_setsockopt(fd, ZSOCK_SOL_TLS, ZSOCK_TLS_HOSTNAME, CLOUD_HOST,
			     strlen(CLOUD_HOST) + 1) ||
	    zsock_connect(fd, addr->ai_addr, addr->ai_addrlen)) {
		rc = -errno;
		if (fd >= 0) {
			zsock_close(fd);
		}
	}
	zsock_freeaddrinfo(addr);
	return rc ? rc : fd;
}
static int request(enum http_method, const char *, const char *, const void *, size_t, bool, void *,
		   size_t);
#include "cloud_store.inc"
#include "workspace.inc"
static bool member(const struct doc *,const char *,const char *);
#include "cloud_policy.inc"
static atomic_t incoming;
static void stream_pause(void)
{
	k_msleep(1);
}
#include "cloud_chunks.h"
struct sink {
	uint8_t *buf;
	size_t cap, n;
	int http, rc;
	bool done;
};
static int receive(struct http_response *r, enum http_final_call end, void *opaque)
{
	struct sink *s = opaque;
	if (s->rc) {
		return s->rc;
	}
	s->http = r->http_status_code;
	if (r->body_frag_len > s->cap - s->n) {
		return s->rc = -EFBIG;
	}
	if (r->body_frag_len) {
		if (s->buf) {
			memcpy(s->buf + s->n, r->body_frag_start, r->body_frag_len);
		} else if (s->http == 200) {
			s->rc = stream_chunk(r->body_frag_start, r->body_frag_len, false);
			if (s->rc) {
				return s->rc;
			}
		}
		s->n += r->body_frag_len;
		if (!s->buf) {
			atomic_set(&incoming, s->n);
		}
	}
	if (end == HTTP_DATA_FINAL) {
		s->done = r->message_complete && (!r->cl_present || s->n == r->content_length);
	}
	return 0;
}
static int request(enum http_method method, const char *url, const char *token, const void *payload,
		   size_t size, bool json, void *out, size_t cap)
{
	if (atomic_get(&cancel_sync) && !committing) return -ECANCELED;
#ifdef FERRARI_CLOUD_READ_ONLY
 if (!read_request(method,url,size)) {
#ifdef ZM_OWNER_PROFILE
  /* Only a first-install opt-in may register via the tablet's code dialog. */
  if (!zm_owner.allow_pair || method != HTTP_POST || token || !size ||
      strcmp(url, "/token/json/2/device/new")) return -EROFS;
#else
  return -EROFS;
#endif
 }
#endif
 atomic_clear(&status);
 int fd = dial();
	if (fd < 0) {
		return fd;
	}
	struct sink sink = {.buf = out, .cap = cap};
	const char *headers[] = {"Connection: close\r\n", NULL, NULL};
	if (token) {
		snprintf(auth, sizeof(auth), "Authorization: Bearer %s\r\n", token);
		headers[1] = auth;
	}
	struct http_request req = {.method = method,
				   .url = url,
				   .host = CLOUD_HOST,
				   .protocol = "HTTP/1.1",
				   .header_fields = headers,
				   .content_type_value =
					   json ? "application/json" : "application/octet-stream",
				   .payload = payload,
				   .payload_len = size,
				   .response = receive,
				   .recv_buf = rx,
				   .recv_buf_len = sizeof(rx)};
	// Include flash write time in the transfer budget for larger objects.
	int budget = out ? 45000 : 120000 + (int)(cap / 128);
	int rc = http_client_req(fd, &req, budget, &sink);
	zsock_close(fd);
	clear(auth, sizeof(auth));
	clear(rx, sizeof(rx));
	atomic_set(&status, sink.http);
	if (sink.rc) {
		return sink.rc;
	}
	if (rc < 0) {
		return rc;
	}
	if (!sink.done) {
		return -EBADMSG;
	}
	if (sink.http == 412) {
		return -ESTALE;
	}
	if (sink.http != 200) return -EPROTO;
	if (!out) return sink.n == cap ? 0 : -EBADMSG;
	return (int)sink.n;
}
static int bearer(char *p, int n)
{
	if (n < 0) {
		return n;
	}
	while (n && (p[n - 1] == '\r' || p[n - 1] == '\n')) {
		p[--n] = 0;
	}
	if (n < 16 || p[0] == '@') {
		return -EBADMSG;
	}
	for (int i = 0; i < n; i++) {
		if (!strchr("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
			    "-_.+/=",
			    p[i]) ||
		    !p[i]) {
			return -EBADMSG;
		}
	}
	p[n] = 0;
	return 0;
}
static int make_uuid(char uuid[37])
{
	uint8_t id[16];
	if (sys_csrand_get(id, sizeof(id))) {
		return -EIO;
	}
	id[6] = (id[6] & 15) | 64;
	id[8] = (id[8] & 63) | 128;

	for (int i = 0, j = 0; i < 16; i++) {
		if (i == 4 || i == 6 || i == 8 || i == 10) {
			uuid[j++] = '-';
		}
		snprintf(uuid + j, 3, "%02x", id[i]);
		j += 2;
	}
	return 0;
}
static int pair_device(void)
{
	char uuid[37], body[192];
	if (make_uuid(uuid)) {
		return -EIO;
	}
	int len = snprintf(body, sizeof(body),
			   "{\"code\":\"%s\",\"deviceDesc\":\"ZMarkable\",\"deviceID\":\"%s\"}",
			   code, uuid);
	clear(code, sizeof(code));
	int n = request(HTTP_POST, "/token/json/2/device/new", NULL, body, len, true, device,
			sizeof(device) - 1);
	clear(body, sizeof(body));
	int rc = bearer(device, n);
	if (rc) {
		return rc;
	}
	step(4);
	rc = cloud_token(device, sizeof(device), true);
	if (!rc) {
		atomic_set(&paired, 1);
	}
	return rc;
}
struct root {
	char *hash;
	int64_t generation;
};
static int get_root(char h[65], int64_t *gen)
{
	char data[1024];
	static const struct json_obj_descr fields[] = {
		JSON_OBJ_DESCR_PRIM(struct root, hash, JSON_TOK_STRING),
		JSON_OBJ_DESCR_PRIM(struct root, generation, JSON_TOK_INT64)};
	int n = request(HTTP_GET, "/sync/v3/root", user, NULL, 0, false, data, sizeof(data) - 1);
	if (n < 0) {
		return n;
	}
	data[n] = 0;
	struct root r = {0};
	if (json_obj_parse(data, n, fields, 2, &r) != 3 || !r.hash || strlen(r.hash) != 64 ||
	    strspn(r.hash, "0123456789abcdef") != 64 || r.generation < 0) {
		return -EBADMSG;
	}
	memcpy(h, r.hash, 65);
	*gen = r.generation;
	return 0;
}
#include "cloud_metadata.inc"
static bool pull_all;
#include "cloud_stream.inc"
#include "cloud_sync.inc"
#include "cloud_edit.inc"
#include "cloud_catalog.inc"
#include "cloud_note.inc"
#include "cloud_browser.inc"
#ifdef FERRARI_READER
#include "cloud_view.inc"
#ifdef FERRARI_FORMAT_AUDIT
#include "format_audit.inc"
#endif
#ifdef FERRARI_PDF_INK
#include "pdf_check.inc"
static atomic_t ink_mode, ink_result;
#endif
static atomic_t measure, first_ms, second_ms, back_ms, measure_rc;
static atomic_t measured_size;
static int benchmark_reader(void)
{
	// Only if no viewer has opened since boot. No publication or UI transfer.
	if (view_count || opened[0]) {
		return -EBUSY;
	}
	atomic_clear(&measured_size);
	bool large = atomic_get(&measure)==5;
	for (uint32_t i = 0; i < db.n; i++) {
		if (large && sizes[i] <= sizeof(book_data)) continue;
		if (kinds[i] != 3 || db.docs[i].partial || db.docs[i].hidden) {
			continue;
		}
		view_index = i;
		view_page = 0;
		uint32_t t = k_uptime_get_32();
		int rc = render_local();
		atomic_set(&first_ms, k_uptime_get_32() - t);
		if (large && !rc && opened_len <= sizeof(book_data)) continue;
		if (rc || view_count < 2) {
			continue;
		}
		atomic_set(&measured_size, opened_len);
		uint8_t before[32], after[32];
		TRY(digest(view_pixels, sizeof(view_pixels), before));
		view_page = 1;
		t = k_uptime_get_32();
		TRY(render_local());
		atomic_set(&second_ms, k_uptime_get_32() - t);
		if (!cache_hit) {
			return -EIO;
		}
		view_page = 0;
		t = k_uptime_get_32();
		TRY(render_local());
		atomic_set(&back_ms, k_uptime_get_32() - t);
		TRY(digest(view_pixels, sizeof(view_pixels), after));
		return !cache_hit || memcmp(before, after, 32) ? -EBADMSG : 0;
	}
	return -ENOENT;
}
#endif
#ifdef FERRARI_PDF_INK
#include "cloud_export.inc"
#else
static unsigned export_revision;
static int export_selected(void){return -ENOTSUP;}
#endif
int sync_export(int i,unsigned rev){
 if(!atomic_get(&paired)||!atomic_cas(&busy,0,1))return -EBUSY;
 if(i< -1||!OPT(i<0?12:11)){atomic_clear(&busy);return -EPERM;}
 selected=i;export_revision=rev;op=4;k_sem_give(&trigger);return 0;
}
static int index_error, token_error;
static unsigned scheduled_runs;
static bool probe;
static int run(void)
{
	progress(0, 0);
	if (!cloud_online()) {
		return -ENETDOWN;
	}
	step(2);
	int rc = set_clock();
	if (rc) {
		return rc;
	}
	if (probe) {
		char reply[2048];
		rc = request(HTTP_GET, "/sync/v3/root", NULL, NULL, 0, false, reply, sizeof(reply));
		return rc == -EPROTO && atomic_get(&status) == 401 ? 0 : (rc < 0 ? rc : -EBADMSG);
	}
	if (!atomic_get(&paired)) {
		if (!code[0]) {
			return -EINVAL;
		}
		step(3);
		rc = pair_device();
		if (rc) {
			return rc;
		}
	} else {
		rc = cloud_token(device, sizeof(device), false);
  token_error=rc;
		if (rc) {
			return rc;
		}
	}
	step(5);
	int n = request(HTTP_POST, "/token/json/2/user/new", device, "", 0, false, user,
			sizeof(user) - 1);
	clear(device, sizeof(device));
	rc = bearer(user, n);
	if (rc) {
		return rc;
	}
	step(6);
	return sync_library();
}
int cloud_start(const uint8_t *p, int len)
{
	if (!endpoint[0]) return -ENOTCONN;
	if (len < 0 || len > 16 || (!p && len)) {
		return -EINVAL;
	}
	if (!atomic_cas(&busy, 0, 1)) {
		return -EBUSY;
	}
	for (int i = 0; i < len; i++) {
		if (!((p[i] >= 'a' && p[i] <= 'z') || (p[i] >= 'A' && p[i] <= 'Z') ||
		      (p[i] >= '0' && p[i] <= '9'))) {
			atomic_clear(&busy);
			return -EINVAL;
		}
	}
	if (len) {
		memcpy(code, p, len);
	}
	code[len] = 0;
	k_sem_give(&trigger);
	return 0;
}
static void worker(void *a, void *b, void *c)
{
	while (!prefs_state()) {
		k_msleep(100);
	}
	int rc = prefs_state() < 0 ? -EIO : 0;
#ifdef ZM_OWNER_PROFILE
	if (!rc && primary_host[0]) {
		if (!zm_owner.ca_len || zm_owner.ca_len > sizeof(zm_owner.ca)) rc = -EINVAL;
		else rc = tls_credential_add(77, TLS_CREDENTIAL_CA_CERTIFICATE,
					     zm_owner.ca, zm_owner.ca_len);
	}
#else
	if (!rc) rc = tls_credential_add(77, TLS_CREDENTIAL_CA_CERTIFICATE, cloud_ca, sizeof(cloud_ca));
#endif
	if (!rc) rc = policy_load();
 if (!rc) {
		rc = cloud_token(device, sizeof(device), false);
		clear(device, sizeof(device));
		if (!rc) {
			atomic_set(&paired, 1);
		}
		if (rc == -ENOENT) {
			rc = 0;
		}
	}
	if (!rc) {
		rc = load_library();
	}
	if (rc) {
		atomic_set(&error, rc);
		step(-2);
		return;
	}
	index_error=catalog();
#ifdef FERRARI_FORMAT_AUDIT
 check_formats();
#endif
 next_auto=k_uptime_get()+60000LL*minutes[OPT(1)];
 step(1);
	for (;;) {
		automatic=false;
  if(k_sem_take(&trigger,K_SECONDS(10))){
   if(!atomic_cas(&busy,0,1))continue;
   if(history_pending){
    k_mutex_lock(&policy_lock,K_FOREVER);
    if(!flush_history())atomic_inc(&revision);
    k_mutex_unlock(&policy_lock);
   }
   if(index_error)index_error=catalog();
   static bool connected;
   bool online=cloud_online();
   if(online&&!connected&&OPT(13)&&!failures)next_auto=0;
   connected=online;
   if(index_error||!auto_due()){atomic_clear(&busy);continue;}
   automatic=true;scheduled_runs++;
  }
#ifdef FERRARI_READER
		if (atomic_get(&measure)) {
			if (view_count || opened[0]) {
				atomic_set(&measure_rc, -EBUSY);
				atomic_clear(&measure);
				atomic_clear(&busy);
				atomic_inc(&revision);
				continue;
			}
#ifdef FERRARI_PDF_INK
			if (atomic_get(&measure) > 1 && atomic_get(&measure) < 5) {
				int mode = atomic_get(&measure);
				atomic_set(&ink_result, check_pdf_layer(mode));
				atomic_set(&ink_mode, mode);
			} else
#endif
			{
				atomic_set(&measure_rc, benchmark_reader());
			}
			close_book();
			opened[0] = 0;
			view_count = 0;
			view_error = 0;
			atomic_clear(&measure);
			atomic_clear(&busy);
			atomic_inc(&revision);
			continue;
		}
		if (op == 11) {
			finish_page();
			op = 0;
			atomic_clear(&rendering);
			atomic_clear(&busy);
			atomic_inc(&revision);
			extern void ferrari_page_ready(void);
			ferrari_page_ready();
			continue;
		}
#endif
		atomic_clear(&error);
		atomic_clear(&status);
		if(!op){
   atomic_set(&running_sync,1);
   read_only=read_only||OPT(2);
#ifdef FERRARI_CLOUD_READ_ONLY
   read_only=true;
#endif
  }
  rc = op >= NEW_FOLDER ? file_operation(selected, op)
		     : op == 4        ? export_selected()
		     : op             ? edit_document(selected, op)
				      : OPT(0)&&!probe ? -EACCES : run();
  if(!op){
   atomic_clear(&running_sync);
   atomic_clear(&cancel_sync);
   committing=false;
   if(!probe)record_result(rc);
  }
		if (op == 4) {
			clear(note_copy, sizeof(note_copy));
			clear(&export_track, sizeof(export_track));
		}
		if (!probe) {
   index_error=catalog();
   if(!rc)rc=index_error;
		}
		clear(code, sizeof(code));
		clear(device, sizeof(device));
		clear(user, sizeof(user));
		atomic_set(&error, rc);
		step(rc ? -1 : probe ? 1 : op ? 10 : 9);
		pull_all = false;
		read_only = false;
		probe = false;
		op = 0;
		atomic_clear(&busy);
		atomic_inc(&revision);
	}
}
#ifdef FERRARI_READER
#define CLOUD_STACK 262144
#else
#define CLOUD_STACK 49152
#endif
K_THREAD_DEFINE(zcloud, CLOUD_STACK, worker, NULL, NULL, NULL, 8, 0, 500);
#ifdef FERRARI_READER
extern uint32_t rust_offline_notices(void);
static void reader_status(const struct shell *s)
{
	unsigned books=0, ink=0;
	k_mutex_lock(&db_lock, K_FOREVER);
	if (indexed_ready && indexed_seq == db.seq) {
		for (unsigned i=0; i<db.n; i++) {
			books += offline_body[i] == BODY_BOOK_MISSING;
			ink += offline_body[i] == BODY_INK_MISSING;
		}
	}
	unsigned free_kib=(END-db.tail)/1024;
#ifdef FERRARI_LIBRARY_MAP
	unsigned capacity=END, documents=db.n;
	uint8_t probe[2];
	int last=cloud_io(capacity-1,probe,1,false);
	int limit=cloud_io(capacity-1,probe,2,false);
	shell_print(s,"viewer storageMiB=%u docs=%u lastRead=%d bounds=%d",capacity>>20,documents,last,limit);
#endif
	k_mutex_unlock(&db_lock);
	shell_print(s, "viewer busy=%d rc=%d pages=%d cached=%d render_ms=%d page=%u previews=%d hits=%d thumb_us=%d",
		    (int)atomic_get(&rendering), (int)atomic_get(&last_reader_rc), (int)atomic_get(&last_pages), (int)atomic_get(&last_hit), (int)atomic_get(&last_ms), (unsigned)atomic_get(&last_page), (int)atomic_get(&thumb_draws), (int)atomic_get(&thumb_hits), (int)atomic_get(&thumb_us));
	shell_print(s,"viewer opens=%d notices=%u thumb_rc=%d failed=%d skipped=%d offline_books=%u offline_ink=%u freeKiB=%u missing_index=%d missing_book=%d missing_ink=%d",
		    (int)atomic_get(&reader_opens), rust_offline_notices(), (int)atomic_get(&last_thumb_rc),
		    (int)atomic_get(&thumb_failures), (int)atomic_get(&thumb_skips), books, ink, free_kib,
		    (int)atomic_get(&missing_index), (int)atomic_get(&missing_book), (int)atomic_get(&missing_ink));
}
#endif
#ifdef FERRARI_READER
static atomic_t web_storage_errors, web_last_storage_rc;
#endif
static int show_cloud(const struct shell *s, size_t n, char **v)
{
#ifdef FERRARI_READER
	if (n == 1) shell_print(s, "cloud phase=web http500=%d last_rc=%d",
		(int)atomic_get(&web_storage_errors), (int)atomic_get(&web_last_storage_rc));
	if (n == 2 && !strcmp(v[1], "reader")) { reader_status(s); return 0; }
#ifdef FERRARI_PDF_INK
	if (n == 2) {
		int mode = !strcmp(v[1], "ink-write")   ? 2
			   : !strcmp(v[1], "ink-check") ? 3
			   : !strcmp(v[1], "ink-clear") ? 4
							: 0;
		if (mode && atomic_get(&paired) && atomic_get(&phase) > 0 &&
		    atomic_cas(&busy, 0, 1)) {
			if (view_count || opened[0] || editing) {
				atomic_clear(&busy);
				return -EBUSY;
			}
			atomic_set(&ink_mode, 0);
			atomic_set(&measure, mode);
			k_sem_give(&trigger);
		}
	}
	shell_print(s, "pdf test=%d rc=%d", (int)atomic_get(&ink_mode),
		    (int)atomic_get(&ink_result));
#endif
	if (n == 2 && (!strcmp(v[1], "benchmark") || !strcmp(v[1],"benchmark-large")) && atomic_get(&paired) && atomic_get(&phase) > 0 &&
	    atomic_cas(&busy, 0, 1)) {
		atomic_set(&measure, !strcmp(v[1],"benchmark-large") ? 5 : 1);
		k_sem_give(&trigger);
	}
	shell_print(s, "benchmark bytes=%u",(unsigned)atomic_get(&measured_size));
	shell_print(s, "benchmark busy=%d rc=%d first_ms=%d second_ms=%d back_ms=%d",
		    (int)atomic_get(&measure), (int)atomic_get(&measure_rc),
		    (int)atomic_get(&first_ms), (int)atomic_get(&second_ms),
		    (int)atomic_get(&back_ms));
#endif
	if (n == 2 && (!strcmp(v[1], "pull") || !strcmp(v[1], "pull-all")) && atomic_get(&paired) && atomic_get(&phase) != -2 &&
	    atomic_cas(&busy, 0, 1)) {
		pull_all = !strcmp(v[1], "pull-all");
		read_only = true;
		k_sem_give(&trigger);
	}
	if (n == 2 && !strcmp(v[1], "check") && atomic_get(&phase) > 0 && atomic_cas(&busy, 0, 1)) {
		probe = true;
		k_sem_give(&trigger);
	}
	int32_t p[6];
	cloud_info(p);
	shell_print(s,"cloud phase=%d auto=%u token_rc=%d index_rc=%d log_rc=%d last=%d/%d done=%d source=%d",
  p[0],scheduled_runs,token_error,index_error,history_error,PROFILE.log[0].result,PROFILE.log[0].http,
  PROFILE.log[0].done&0xffff,PROFILE.log[0].done>>16);
 if (!p[5]) shell_print(s,"cloud phase=%d verified_parts=%u largest_bytes=%u large_content=%u",p[0],checked_parts,largest_part,large_content);
 int named = 0, partial = 0, dirty = 0, conflicts = 0, types[5] = {0};
	k_mutex_lock(&db_lock, K_FOREVER);
	for (uint32_t i = 0; i < db.n; i++) {
		const struct doc *d = db.docs + i;
		named += !!d->title[0];
		partial += d->partial;
		dirty += !!strcmp(d->local, d->base);
		conflicts += d->conflict;
		types[kinds[i]]++;
	}
	shell_print(s,
		    "catalog seq=%u named=%d partial=%d dirty=%d conflicts=%d "
		    "folders=%d notes=%d "
		    "pdf=%d epub=%d used=%u",
		    db.seq, named, partial, dirty, conflicts, types[1], types[2], types[3],
		    types[4], db.tail);
	k_mutex_unlock(&db_lock);
	shell_print(s,"cloud phase=%d policy=%u profile=%d paused=%d interval=%d freeKiB=%u download=%d readonly=%d",
  p[0],prefs_sync.seq,alternate,OPT(0),minutes[OPT(1)],(END-db.tail)/1024,OPT(2),
#ifdef FERRARI_CLOUD_READ_ONLY
  1
#else
  0
#endif
 );
 shell_print(s, "progress done=%d total=%d large_bytes=%d", (int)atomic_get(&done_docs),
		    (int)atomic_get(&total_docs), (int)atomic_get(&incoming));
	shell_print(s, "cloud phase=%d error=%d http=%d paired=%d documents=%d busy=%d ui_restored=%u",
		    p[0], p[1], p[2], p[3], p[4], p[5], (unsigned)atomic_get(&ui_restored));
#ifdef FERRARI_READER
#ifdef FERRARI_PDF_INK
	unsigned drafts=0,saved=0,pins=0;
	BITMAP_LOCK();
	if(layer_bank>=0){
		for(unsigned i=0;i<NOTE_SLOTS;i++) if(note_index(i)>=0){
			if(current_dir.notes[i].saved) saved++; else drafts++;
			pins+=current_dir.notes[i].pinned!=0;
		}
	}
	BITMAP_UNLOCK();
	shell_print(s, "pdf layer=%d edits=%u bank=%d revision=%u saves=%d restores=%d note_rc=%d moves=%d doc_rev=%u points=%u drafts=%u local=%u pins=%u draft_draws=%d draft_hits=%d draft_us=%d", pdf_status(), layer_commits,
		    layer_bank, current_dir.seq, (int)atomic_get(&note_saves), (int)atomic_get(&note_restores), (int)atomic_get(&note_result), (int)atomic_get(&canvas_moves), opened_revision, opened_points, drafts,saved,pins,
            (int)atomic_get(&draft_draws), (int)atomic_get(&draft_hits), (int)atomic_get(&draft_us));
#endif
	reader_status(s);
#endif
	return 0;
}
SHELL_CMD_REGISTER(cloud, NULL, "Cloud status only", show_cloud);

#ifdef FERRARI_READER
#include "web.inc"
#endif

#pragma once
#include "cloud_index.h"
#define BANK  (640u * 1024u)
#define START (8192u + 2 * BANK)
#ifndef END
#define END   (16u * 1024u * 1024u)
#endif
#define TRY(expr)                                                                                  \
	do {                                                                                       \
		int result_ = (expr);                                                              \
		if (result_ < 0)                                                                   \
			return result_;                                                            \
	} while (0)
struct doc {
	char id[64], base[65], local[65], remote[65], title[96];
	uint8_t conflict, pinned, partial, hidden;
};
struct object {
	uint8_t hash[32];
	uint32_t off, len;
};
struct catalog {
	uint32_t version, seq, n, used, tail;
	char binding[16];
	struct doc docs[DOCS];
	struct object obj[OBJECTS];
};
struct stamp {
	uint32_t seq, size;
	uint8_t hash[32];
};
static struct catalog db, work;
BUILD_ASSERT(sizeof(db) + 512 <= BANK);
static uint8_t buf[MAX_INDEX + 1], scratch[8192], digests[PARTS * 32];
static struct entry root_list[DOCS], files[PARTS];
static K_MUTEX_DEFINE(db_lock);
static int digest(const void *p, size_t n, uint8_t out[32])
{
	size_t got = 0;
	return psa_hash_compute(PSA_ALG_SHA_256, p, n, out, 32, &got) || got != 32 ? -EIO : 0;
}
static void hexstr(const uint8_t *d, char h[65])
{
	const char *table = "0123456789abcdef";
	for (int i = 0; i < 32; i++) {
		h[2 * i] = table[d[i] >> 4];
		h[2 * i + 1] = table[d[i] & 15];
	}
	h[64] = 0;
}
static int tree(const struct entry *e, int n, char h[65])
{
	uint8_t hash[32];
	for (int i = 0; i < n; i++) {
		TRY(unhex(e[i].hash, digests + i * 32));
	}
	TRY(digest(digests, n * 32, hash));
	hexstr(hash, h);
	return 0;
}
static int verify_index(int len, bool root, const char *h, int *v)
{
	struct entry *items = root ? root_list : files;
	int n = parse_index((char *)buf, len, root, items, root ? DOCS : PARTS, v);
	TRY(n);
	char got[65];
	TRY(tree(items, n, got));
	return strcmp(got, h) ? -EBADMSG : n;
}
static size_t db_size(const struct catalog *d)
{
	return offsetof(struct catalog, obj) + sizeof(struct object) * d->used;
}
static int load_library(void)
{
	db = (struct catalog){.version = 1, .tail = START};
	memcpy(db.binding, CLOUD_BINDING, 16);
	bool used = false;
	for (int i = 0; i < 2; i++) {
		uint32_t off = 8192 + i * BANK;
		struct stamp s = {0};
		TRY(cloud_io(off, &s, sizeof(s), false));
		if (!s.seq && !s.size) {
			continue;
		}
		used = true;
		if (s.seq <= db.seq || s.seq % 2 != i || s.size < offsetof(struct catalog, obj) ||
		    s.size > sizeof(work)) {
			continue;
		}
		TRY(cloud_io(off + 512, &work, s.size, false));
		uint8_t h[32];
		TRY(digest(&work, s.size, h));
		if (memcmp(s.hash, h, 32) || s.seq != work.seq || work.version != 1 ||
		    work.n > DOCS || work.used > OBJECTS || s.size != db_size(&work) ||
		    work.tail < START || work.tail > END ||
		    memcmp(work.binding, CLOUD_BINDING, 16)) {
			continue;
		}
		uint32_t pos = START;
		for (uint32_t j = 0; j < work.used; j++) {
			const struct object *o = work.obj + j;
			if (o->off != pos || o->len > END - pos) {
				return -EBADMSG;
			}
			pos += o->len;
		}
		if (pos != work.tail) {
			return -EBADMSG;
		}
		for (unsigned j = 0; j < work.n; j++) {
			struct doc *d = work.docs + j;
			if (d->id[63] || d->title[95] || d->base[64] || d->local[64] ||
			    d->remote[64]) {
				return -EBADMSG;
			}
		}
		db = work;
	}
	atomic_set(&entries, db.n);
	return used && !db.seq ? -EBADMSG : 0;
}
static int save_library(void)
{
	if (db.seq == UINT32_MAX) {
		return -EOVERFLOW;
	}
	work.seq = db.seq + 1;
	uint32_t pos = 8192 + (work.seq % 2) * BANK;
	struct stamp s = {.seq = work.seq, .size = db_size(&work)};
	TRY(digest(&work, s.size, s.hash));
	TRY(cloud_io(pos + 512, &work, s.size, true));
	for (uint32_t i = 0; i < s.size; i += sizeof(scratch)) {
		size_t n = MIN(sizeof(scratch), s.size - i);
		TRY(cloud_io(pos + 512 + i, scratch, n, false));
		if (memcmp(scratch, (uint8_t *)&work + i, n)) {
			return -EIO;
		}
	}
	TRY(cloud_io(pos, &s, sizeof(s), true));
	struct stamp check;
	TRY(cloud_io(pos, &check, sizeof(check), false));
	if (memcmp(&check, &s, sizeof(s))) {
		return -EIO;
	}
	k_mutex_lock(&db_lock, K_FOREVER);
	db = work;
	atomic_set(&entries, db.n);
	k_mutex_unlock(&db_lock);
	return 0;
}
static struct object *lookup(const uint8_t key[32])
{
	for (uint32_t i = 0; i < work.used; i++) {
		if (!memcmp(work.obj[i].hash, key, 32)) {
			return work.obj + i;
		}
	}
	return NULL;
}
static int object_write(const char *h, size_t len)
{
	uint8_t key[32];
	TRY(unhex(h, key));
	struct object *o = lookup(key);
	if (o) {
		return o->len == len ? 0 : -EBADMSG;
	}
	if (work.used >= OBJECTS || len > END - work.tail) {
		return -ENOSPC;
	}
	TRY(cloud_io(work.tail, buf, len, true));
	for (size_t i = 0; i < len; i += sizeof(scratch)) {
		size_t n = MIN(len - i, sizeof(scratch));
		TRY(cloud_io(work.tail + i, scratch, n, false));
		if (memcmp(buf + i, scratch, n)) {
			return -EIO;
		}
	}
	o = work.obj + work.used++;
	memcpy(o->hash, key, 32);
	o->off = work.tail;
	o->len = len;
	work.tail += len;
	return 0;
}
static int object_read(const char *h, bool index, bool fetch)
{
	uint8_t key[32], check[32];
	TRY(unhex(h, key));
	struct object *o = lookup(key);
	int len;
	if (!o) {
		if (!fetch) {
			return -ENOENT;
		}
		char url[96];
		snprintf(url, sizeof(url), "/sync/v3/files/%s", h);
		len = request(HTTP_GET, url, user, NULL, 0, false, buf, MAX_INDEX);
		TRY(len);
	} else {
		if (o->len > MAX_INDEX) {
			return -EFBIG;
		}
		len = o->len;
		TRY(cloud_io(o->off, buf, len, false));
	}
	buf[len] = 0;
	if (!index) {
		TRY(digest(buf, len, check));
		if (memcmp(check, key, 32)) {
			return -EBADMSG;
		}
	}
	if (!o) {
		TRY(object_write(h, len));
	}
	return len;
}
static int document_index(const char *h, bool fetch, int *v)
{
	int len = object_read(h, true, fetch);
	TRY(len);
	return verify_index(len, false, h, v);
}

#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#include <stdio.h>
#include <errno.h>
#define DOCS      512
#define PARTS     2048
#define OBJECTS   8192
#define MAX_INDEX (512 * 1024)
struct entry {
	char name[160], hash[65];
	uint32_t count, size;
};
static int hexval(char ch)
{
	if (ch >= '0' && ch <= '9') {
		return ch - '0';
	}
	if (ch >= 'a' && ch <= 'f') {
		return ch - 'a' + 10;
	}
	return -1;
}
static int unhex(const char *text, uint8_t out[32])
{
	if (strlen(text) != 64) {
		return -EBADMSG;
	}
	for (int i = 0; i < 32; i++) {
		int a = hexval(text[i * 2]), b = hexval(text[i * 2 + 1]);
		if (a < 0 || b < 0) {
			return -EBADMSG;
		}
		out[i] = a * 16 + b;
	}
	return 0;
}
static int number(const char *p, uint32_t *out)
{
	if (!*p) {
		return -EBADMSG;
	}
	uint32_t v = 0;
	while (*p) {
		unsigned x = *p++ - '0';
		if (x > 9 || v > (UINT32_MAX - x) / 10) {
			return -EBADMSG;
		}
		v = v * 10 + x;
	}
	*out = v;
	return 0;
}
static int parse_index(char *raw, size_t len, bool root, struct entry *e, int limit, int *version)
{
	if (len < 2 || memchr(raw, 0, len) || raw[1] != '\n' || (raw[0] != '3' && raw[0] != '4')) {
		return -EBADMSG;
	}
	*version = raw[0] - '0';
	char *pos = raw + 2, *end = raw + len;
	int n = 0;
	uint64_t total = 0;
	char *summary = NULL;
	while (pos < end) {
		char *nl = memchr(pos, '\n', end - pos);
		if (!nl) {
			return -EBADMSG;
		}
		*nl = 0;
		if (*version == 4 && !summary) {
			summary = pos;
			pos = nl + 1;
			continue;
		}
		if (n >= limit) {
			return -E2BIG;
		}
		char *fields[5] = {pos};
		for (int k = 1; k < 5; k++) {
			char *sep = strchr(fields[k - 1], ':');
			if (!sep) {
				return -EBADMSG;
			}
			*sep = 0;
			fields[k] = sep + 1;
		}
		if (strlen(fields[0]) != 64 || strcmp(fields[1], root ? "80000000" : "0") ||
		    !*fields[2] || strlen(fields[2]) >= sizeof(e->name) ||
		    (n && strcmp(e[n - 1].name, fields[2]) >= 0) ||
		    number(fields[3], &e[n].count) || number(fields[4], &e[n].size)) {
			return -EBADMSG;
		}
		strcpy(e[n].name, fields[2]);
		strcpy(e[n].hash, fields[0]);
		total += e[n++].size;
		pos = nl + 1;
	}
	if (*version == 4) {
		char check[64];
		snprintf(check, sizeof(check), "0:.:%d:%llu", n, (unsigned long long)total);
		if (!summary || strcmp(check, summary)) {
			return -EBADMSG;
		}
	}
	return n;
}
static int encode_index(char *dst, size_t cap, bool root, const struct entry *e, int n, int v)
{
	uint64_t total = 0;
	for (int i = 0; i < n; i++) {
		total += e[i].size;
	}
	int used = v == 4 ? snprintf(dst, cap, "4\n0:.:%d:%llu\n", n, (unsigned long long)total)
			  : snprintf(dst, cap, "3\n");
	if (used < 0 || (size_t)used >= cap) {
		return -EFBIG;
	}
	for (int i = 0; i < n; i++) {
		int m = snprintf(dst + used, cap - used, "%s:%s:%s:%u:%u\n", e[i].hash,
				 root ? "80000000" : "0", e[i].name, e[i].count, e[i].size);
		if (m < 0 || (size_t)m >= cap - used) {
			return -EFBIG;
		}
		used += m;
	}
	return used;
}
enum decision {
	TAKE_REMOTE,
	KEEP_LOCAL,
	CONFLICT
};
static enum decision decide(const char *base, const char *ours, const char *theirs)
{
	if (!strcmp(ours, theirs)) {
		return TAKE_REMOTE;
	}
	if (!*theirs) {
		return CONFLICT;
	}
	if (!strcmp(base, ours)) {
		return TAKE_REMOTE;
	}
	if (!strcmp(base, theirs)) {
		return KEEP_LOCAL;
	}
	return CONFLICT;
}

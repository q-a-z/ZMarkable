#pragma once
#include "book_format.h"
// Called by the catalog worker with files[] and work from the same revision.
// Partial can mean an unrelated attachment is missing. Test the actual source.
enum { BODY_AVAILABLE, BODY_BOOK_MISSING, BODY_INK_MISSING };
static bool ink_entry(const char *name)
{
	const char *slash = strrchr(name, '/');
	return slash && strlen(slash + 1) == 39 && !strcmp(slash + 37, ".rm");
}

// A content JSON can contain a huge page list. Its type hint is redundant
// when the manifest itself includes the primary book or notebook sheets.
static unsigned manifest_kind(const struct doc *d, int n)
{
	unsigned kind = 0;
	for (int i = 0; i < n; i++) {
		const char *name = files[i].name;
		int book = book_member(d->id,name);
		if (book) return book;
		if (ink_entry(name)) kind = 2;
	}
	return kind;
}

static uint8_t missing_body(const struct doc *d, int n)
{
	bool ink = false, local_ink = false;
	for (int i = 0; i < n; ++i) {
		const struct entry *e = &files[i];
		bool book = book_member(d->id,e->name) != 0;
		if (!book && (local_ink || !ink_entry(e->name))) continue;
		uint8_t key[32];
		// Malformed hashes are reader errors, never classify them as offline.
		if (unhex(e->hash, key) < 0) return BODY_AVAILABLE;
		bool present = lookup(key) != NULL;
		if (book) return present ? BODY_AVAILABLE : BODY_BOOK_MISSING;
		ink = true;
		local_ink = present;
	}
	return ink && !local_ink ? BODY_INK_MISSING : BODY_AVAILABLE;
}

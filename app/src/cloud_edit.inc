// Keep unknown JSON fields byte-for-byte, including document type and parent.
static int pin_offset(const uint8_t *p, int n, bool *value)
{
	int depth = 0, at = -1;
	for (int i = 0; i < n; i++) {
		if (p[i] == '{' || p[i] == '[') {
			depth++;
		}
		if (p[i] == '}' || p[i] == ']') {
			depth--;
		}
		if (depth < 0) {
			return -EBADMSG;
		}
		if (p[i] != '"') {
			continue;
		}
		int start = ++i;
		while (i < n && p[i] != '"') {
			if (p[i] == '\\') {
				i++;
			}
			i++;
		}
		if (i >= n) {
			return -EBADMSG;
		}
		if (depth != 1 || i - start != 6 || memcmp(p + start, "pinned", 6)) {
			continue;
		}
		int j = i + 1;
		while (j < n && strchr(" \t\r\n", p[j])) {
			j++;
		}
		if (j == n || p[j++] != ':') {
			continue;
		}
		while (j < n && strchr(" \t\r\n", p[j])) {
			j++;
		}
		if (at >= 0) {
			return -EBADMSG;
		}
		if (j + 4 <= n && !memcmp(p + j, "true", 4)) {
			*value = true;
		} else if (j + 5 <= n && !memcmp(p + j, "false", 5)) {
			*value = false;
		} else {
			return -EBADMSG;
		}
		at = j;
	}
	return depth ? -EBADMSG : at < 0 ? -ENOTSUP : at;
}
static int toggle_favorite(struct doc *d)
{
	if (d->conflict || d->partial) {
		return -EBUSY;
	}
	int version;
	int n = document_index(d->local, false, &version);
	TRY(n);
	for (int i = 0; i < n; i++) {
		struct entry *e = files + i;
		if (!member(d, e->name, ".metadata")) {
			continue;
		}
		int len = object_read(e->hash, false, false);
		TRY(len);
		if (len >= MAX_INDEX) {
			return -EFBIG;
		}
		bool old = false;
		int at = pin_offset(buf, len, &old);
		TRY(at);
		int prev = old ? 4 : 5, next = old ? 5 : 4;
		memmove(buf + at + next, buf + at + prev, len - at - prev);
		memcpy(buf + at, old ? "false" : "true", next);
		len += next - prev;
		uint8_t sha[32];
		TRY(digest(buf, len, sha));
		hexstr(sha, e->hash);
		e->size = len;
		TRY(object_write(e->hash, len));
		TRY(tree(files, n, d->local));
		len = encode_index((char *)buf, MAX_INDEX, false, files, n, version);
		TRY(len);
		TRY(object_write(d->local, len));
		d->pinned = !old;
		return save_library();
	}
	return -ENOTSUP;
}
static int edit_document(uint32_t idx, int op)
{
	work = db;
	if (idx >= work.n) {
		return -EINVAL;
	}
	struct doc *d = work.docs + idx;
	if (op == 1) {
		return toggle_favorite(d);
	}
	if (!d->conflict || !d->remote[0]) {
		return -EINVAL;
	}
	bool wanted = d->pinned;
	if (op == 2 || op == 3) {
		int v, n = document_index(d->remote, false, &v);
		TRY(n);
		d->partial = 0;
		for (int i = 0; i < n; i++) {
			if (files[i].size > MAX_INDEX) {
				uint8_t key[32];
				TRY(unhex(files[i].hash, key));
				if (!lookup(key)) {
					d->partial = 1;
				}
				continue;
			}
			int len = object_read(files[i].hash, false, false);
			if (len == -ENOENT) {
				d->partial = 1;
				continue;
			}
			TRY(len);
			if (member(d, files[i].name, ".metadata")) {
				TRY(metadata(d, len));
			}
		}
		strcpy(d->local, d->remote);
	} else {
		return -EINVAL;
	}
	strcpy(d->base, d->remote);
	d->conflict = 0;
	// Reapply just the local star to the newest server version. Never replace pages.
	if (op == 3 && wanted != d->pinned) {
		return toggle_favorite(d);
	}
	return save_library();
}
static uint32_t indexed_seq;
static bool indexed_ready;
// Derived metadata, never serialized. Publish only together with the matching index.
static uint8_t offline_body[DOCS];
static bool body_offline(uint32_t i)
{
	// Caller holds db_lock. A stale snapshot must never hide a newly fetched file.
	return indexed_ready && indexed_seq == db.seq && i < db.n && offline_body[i];
}
int cloud_row(uint32_t i, char *title)
{
	k_mutex_lock(&db_lock, K_FOREVER);
	int flags = -1;
	if (i < db.n) {
		struct doc *d = db.docs + i;
		memcpy(title, d->title, 96);
		flags = (body_offline(i) ? 64 : 0) | (d->hidden << 5) | d->pinned | d->partial << 1 | d->conflict << 2 |
			(!!strcmp(d->local, d->base)) << 3 | (!d->remote[0] && !!d->base[0]) << 4;
	}
	k_mutex_unlock(&db_lock);
	return flags;
}
static int op;
static uint32_t selected;
int cloud_edit(uint32_t idx, int action)
{
	if (action < 1 || action > 3 || !atomic_get(&paired) || !atomic_cas(&busy, 0, 1)) {
		return -EBUSY;
	}
	selected = idx;
	op = action;
	k_sem_give(&trigger);
	return 0;
}

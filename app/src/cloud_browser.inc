// Stable row numbers: catalog entries are appended, never removed.
// Commands run on zcloud, sharing the same snapshot and commit path as sync.
enum {
	NEW_FOLDER = 5,
	RENAME,
	MOVE,
	COPY_FILE,
	HIDE,
	RESTORE
};
static struct browser_request {
	uint32_t dest;
	char name[96];
} pending;
static uint8_t batch[DOCS / 8];
int cloud_batch(int action, uint32_t dest, const uint8_t *mask)
{
	if (!mask || (action != MOVE && action != HIDE && action != RESTORE)) {
		return -EINVAL;
	}
	if (!atomic_get(&paired) || !atomic_cas(&busy, 0, 1)) {
		return -EBUSY;
	}
	memcpy(batch, mask, sizeof(batch));
	pending.dest = dest;
	selected = UINT32_MAX;
	op = action;
	k_sem_give(&trigger);
	return 0;
}

int cloud_file(uint32_t idx, int action, uint32_t dest, const char *name, uint32_t len)
{
	if (action < NEW_FOLDER || action > RESTORE || len >= sizeof(pending.name)) {
		return -EINVAL;
	}
	if (!atomic_get(&paired) || !atomic_cas(&busy, 0, 1)) {
		return -EBUSY;
	}
	for (uint32_t i = 0; i < len; i++) {
		if (!name || (uint8_t)name[i] < 32 || strchr("/\\\"", name[i])) {
			atomic_set(&busy, 0);
			return -EINVAL;
		}
	}
	if (len) {
		memcpy(pending.name, name, len);
	}
	pending.name[len] = 0;
	pending.dest = dest;
	selected = idx;
	op = action;
	k_sem_give(&trigger);
	return 0;
}

// Locate a single top-level string, retaining all other bytes of the metadata.
static int replace_string(int len, const char *key, const char *value)
{
	int depth = 0, begin = -1, end = -1;
	for (int i = 0; i < len; i++) {
		if (buf[i] == '{' || buf[i] == '[') {
			depth++;
		}
		if (buf[i] == '}' || buf[i] == ']') {
			depth--;
		}
		if (depth < 0) {
			return -EBADMSG;
		}
		if (buf[i] != '"') {
			continue;
		}
		int start = ++i;
		while (i < len && buf[i] != '"') {
			if (buf[i] == '\\') {
				i++;
			}
			i++;
		}
		if (i >= len) {
			return -EBADMSG;
		}
		if (depth != 1 || (size_t)(i - start) != strlen(key) ||
		    memcmp(buf + start, key, i - start)) {
			continue;
		}
		int j = i + 1;
		while (j < len && strchr(" \t\r\n", buf[j])) {
			j++;
		}
		if (j >= len || buf[j++] != ':') {
			continue;
		}
		while (j < len && strchr(" \t\r\n", buf[j])) {
			j++;
		}
		if (begin >= 0 || j >= len || buf[j++] != '"') {
			return -EBADMSG;
		}
		begin = j;
		while (j < len && buf[j] != '"') {
			if (buf[j] == '\\') {
				j++;
			}
			j++;
		}
		if (j >= len) {
			return -EBADMSG;
		}
		end = i = j;
	}
	if (depth || begin < 0) {
		return -ENOTSUP;
	}
	int size = strlen(value);
	if (len - (end - begin) + size >= MAX_INDEX) {
		return -EFBIG;
	}
	memmove(buf + begin + size, buf + end, len - end);
	memcpy(buf + begin, value, size);
	return len - (end - begin) + size;
}
static int destination(uint32_t dest, uint32_t source)
{
	for (unsigned depth = 0; dest != UINT32_MAX; depth++) {
		if (dest >= db.n || dest == source || depth >= db.n || kinds[dest] != 1 ||
		    db.docs[dest].hidden || db.docs[dest].conflict) {
			return -EINVAL;
		}
		dest = parents[dest];
	}
	return 0;
}
static int stage_file_origin(uint32_t idx, int action, bool local)
{
	uint32_t dest = pending.dest;
	char *name = pending.name;
	if (action != NEW_FOLDER && idx >= db.n) {
		return -EINVAL;
	}
	struct doc *d = action == NEW_FOLDER ? NULL : &work.docs[idx];
	if (action == RESTORE || action == HIDE) {
		if (action == HIDE && d->base[0] && strcmp(d->local, d->base)) {
			return -EBUSY;
		}
		d->hidden = action == HIDE;
		return 0;
	}
	if (d && (d->hidden || d->partial || d->conflict)) {
		return -EBUSY;
	}
	if (action != MOVE && (!*name || !strcmp(name, ".") || !strcmp(name, ".."))) {
		return -EINVAL;
	}
	if (action == RENAME) {
		dest = parents[idx];
	}
	TRY(destination(dest, action == MOVE ? idx : UINT32_MAX));
	const char *parent = dest == UINT32_MAX ? "" : work.docs[dest].id;
	if (strspn(parent, "0123456789abcdefABCDEF-") != strlen(parent)) {
		return -EINVAL;
	}
	if (action == COPY_FILE && kinds[idx] == 1) {
		return -ENOTSUP;
	}
	for (uint32_t i = 0; i < db.n; i++) {
		if (parents[i] == dest && !(i == idx && (action == MOVE || action == RENAME)) &&
		    !strcmp(db.docs[i].title, action == MOVE ? d->title : name)) {
			return -EEXIST;
		}
	}
	int fmt = 3, n = 2, len;
	if (d) {
		n = document_index(d->local, false, &fmt);
		TRY(n);
	}
	if (action == NEW_FOLDER || action == COPY_FILE) {
		if (work.n == DOCS) {
			return -ENOSPC;
		}
		struct doc *fresh = work.docs + work.n++;
		memset(fresh, 0, sizeof(*fresh));
		TRY(make_uuid(fresh->id));
        if(local) fresh->id[14]='8';
		if (d) {
			size_t old = strlen(d->id);
			for (int k = 0; k < n; k++) {
				char *p = files[k].name;
				if (strncmp(p, d->id, old) || (p[old] != '.' && p[old] != '/') ||
				    strlen(p + old) + 36 >= sizeof(files[k].name)) {
					return -ENOTSUP;
				}
				memmove(p + 36, p + old, strlen(p + old) + 1);
				memcpy(p, fresh->id, 36);
			}
			fresh->pinned = d->pinned;
		}
		d = fresh;
	}
	if (action == NEW_FOLDER) {
		TRY(set_clock());
		memcpy(buf, "{}", 2);
		TRY(note_part(0, d->id, ".content", 2));
		len = snprintf((char *)buf, MAX_INDEX,
			       "{\"type\":\"CollectionType\",\"visibleName\":\"%s\","
			       "\"parent\":\"%s\",\"pinned\":false,\"deleted\":false,"
			       "\"lastModified\":\"%lld\",\"version\":1}",
			       name, parent, (long long)time(NULL) * 1000);
		TRY(note_part(1, d->id, ".metadata", len));
	} else {
		int k = 0;
		while (k < n && !member(d, files[k].name, ".metadata")) {
			k++;
		}
		if (k == n) {
			return -EBADMSG;
		}
		len = object_read(files[k].hash, false, false);
		TRY(len);
		if (action != MOVE) {
			len = replace_string(len, "visibleName", name);
			TRY(len);
		}
		if (action != RENAME) {
			len = replace_string(len, "parent", parent);
			TRY(len);
		}
		TRY(note_part(k, d->id, ".metadata", len));
	}
	if (action != MOVE) {
		strcpy(d->title, name);
	}
	TRY(tree(files, n, d->local));
	len = encode_index((char *)buf, MAX_INDEX, false, files, n, fmt);
	TRY(len);
	TRY(object_write(d->local, len));
	return 0;
}

static int stage_file(uint32_t idx,int action){return stage_file_origin(idx,action,false);}

// Publish a single snapshot only if every selected item can be changed.
static int file_operation(uint32_t idx, int action)
{
	work = db;
	if (idx != UINT32_MAX || action == NEW_FOLDER) {
		TRY(stage_file(idx, action));
	} else {
		unsigned staged = 0;
		for (unsigned i = 0; i < DOCS; i++) {
			if (!(batch[i / 8] & (1u << (i % 8)))) {
				continue;
			}
			if (i >= db.n) {
				return -EINVAL;
			}
			if (action == MOVE) {
				for (unsigned j = 0; j < i; j++) {
					if ((batch[j / 8] & (1u << (j % 8))) &&
					    !strcmp(db.docs[i].title, db.docs[j].title)) {
						return -EEXIST;
					}
				}
			}
			TRY(stage_file(i, action));
			staged++;
		}
		if (!staged) {
			return -EINVAL;
		}
	}
	return save_library();
}

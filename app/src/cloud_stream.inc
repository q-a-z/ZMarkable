static int verify_local_object(uint32_t start, uint32_t length, const uint8_t key[32])
{
	uint8_t hash[32];
	psa_hash_operation_t op = PSA_HASH_OPERATION_INIT;
	if (psa_hash_setup(&op, PSA_ALG_SHA_256)) {
		return -EIO;
	}
	int rc = 0;
	for (uint32_t off = 0; off < length; off += CHUNK) {
		size_t n = MIN(CHUNK, length - off);
		rc = cloud_io(start + off, buf, n, false);
		if (!rc && psa_hash_update(&op, buf, n)) {
			rc = -EIO;
		}
		stream_pause();
		if (rc) {
			break;
		}
	}
	size_t n = 0;
	if (!rc &&
	    (psa_hash_finish(&op, hash, sizeof(hash), &n) || n != 32 || memcmp(key, hash, 32))) {
		rc = -EBADMSG;
	}
	psa_hash_abort(&op);
	return rc;
}
// Download large objects directly into unpublished space. Verify the bytes
// read back from disk before admitting an object to the next catalog.
static int stream_object(const struct entry *e)
{
	uint8_t key[32];
	TRY(unhex(e->hash, key));
	struct object *old = lookup(key);
	if (old) {
		if (old->len != e->size) return -EBADMSG;
		return pull_all ? verify_local_object(old->off, old->len, key) : 0;
	}
	if (work.used >= OBJECTS || e->size > END - work.tail ||
	    END - work.tail - e->size < 2 * MAX_INDEX) {
		return -ENOSPC;
	}
	char url[96];
	snprintf(url, sizeof(url), "/sync/v3/files/%s", e->hash);
	atomic_clear(&incoming);
	stream_fill = 0;
	stream_pos = work.tail;
	int rc = request(HTTP_GET, url, user, NULL, 0, false, NULL, e->size);
	if (!rc) rc = stream_chunk(NULL, 0, true);
	if (!rc && stream_pos - work.tail != e->size) rc = -EBADMSG;
	stream_pos = stream_fill = 0;
	TRY(rc);
	TRY(verify_local_object(work.tail, e->size, key));
	struct object *o = work.obj + work.used++;
	memcpy(o->hash, key, 32);
	o->off = work.tail;
	o->len = e->size;
	work.tail += e->size;
	return 0;
}

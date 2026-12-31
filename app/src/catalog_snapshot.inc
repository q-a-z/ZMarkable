static int catalog(void)
{
	if (indexed_ready && indexed_seq == db.seq) return 0;
 work = db;
	static uint8_t missing[DOCS];
	static uint32_t view[DOCS], up[DOCS], bytes[DOCS];
	for (uint32_t i = 0; i < work.n; i++) {
		view[i] = bytes[i] = 0;
		up[i] = UINT32_MAX;
		// Publish a complete snapshot only. An I/O error cannot clear the
  // previous type, folder or size, even if the earlier rows succeeded.
  TRY(describe(work.docs + i, view + i, up + i, bytes + i, missing + i));
	}
	k_mutex_lock(&db_lock, K_FOREVER);
	#ifdef __ZEPHYR__
 for(unsigned i=0;i<work.n;i++)memcpy(db.docs[i].title,work.docs[i].title,96);
#endif
 memcpy(parents, up, sizeof(up));
	memcpy(sizes, bytes, sizeof(bytes));
	memcpy(kinds, view, sizeof(kinds));
	memcpy(offline_body, missing, sizeof(offline_body));
	indexed_seq = db.seq;
	indexed_ready = true;
	k_mutex_unlock(&db_lock);
	
 atomic_inc(&revision);return 0;
}
uint32_t cloud_kind(uint32_t i)
{
	k_mutex_lock(&db_lock, K_FOREVER);
	uint32_t kind = i < db.n ? kinds[i] : 0;
	k_mutex_unlock(&db_lock);
	return kind;
}

void cloud_details(uint32_t i, uint32_t *out)
{
	k_mutex_lock(&db_lock, K_FOREVER);
	if (i < db.n) {
		out[0] = parents[i];
		out[1] = sizes[i];
		out[2] = kinds[i];
	}
	k_mutex_unlock(&db_lock);
}

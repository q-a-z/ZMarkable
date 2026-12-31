// Access only mapped sectors of the preallocated B file. The two markers
// and their sectors are never writable, even when the file is open.
static uint32_t cloud_block(uint32_t n)
{
	for (int i = 0; i < sys_get_le16(cloud_extent + 2); i++) {
		const uint8_t *e = cloud_extent + 12 + i * 12;
		uint32_t delta = n - sys_get_le32(e);
		if (delta < sys_get_le16(e + 4)) {
			return sys_get_le32(e + 8) + delta;
		}
	}
	return 0;
}
static int cloud_open(void)
{
	int rc = verify_file();
	if (rc) {
		return rc;
	}
	rc = sector(CLOUD_INODE_BLOCK * 8 + CLOUD_INODE_OFFSET / 512, block, false);
	if (rc) {
		return rc;
	}
	const uint8_t *p = (uint8_t *)block + CLOUD_INODE_OFFSET % 512;
	if ((sys_get_le16(p) & 0xf03f) != 0x8000 || sys_get_le32(p + 4) != VOLUME_SIZE ||
	    sys_get_le32(p + 108) != 0 || sys_get_le16(p + 26) != 1 ||
	    !(sys_get_le32(p + 32) & 0x80000) || memcmp(p + 40, cloud_extent, 60)) {
		return -ESTALE;
	}
	for (int i = 0; i < 2; i++) {
		rc = sector(cloud_block(i) * 8, block, false);
		if (rc) {
			return rc;
		}
		if (memcmp(block, CLOUD_MARKER, 40)) {
			return -ESTALE;
		}
	}
	return 0;
}
int cloud_io(uint32_t pos, void *buf, size_t len, bool write)
{
	#ifdef LIB_PRIMARY
	const unsigned limit = LIB_BYTES;
#else
	const unsigned limit = VOLUME_SIZE;
#endif
	if (pos < 8192 || pos >= limit || len > limit - pos) {
		return -ERANGE;
	}
	k_mutex_lock(&disk_lock, K_FOREVER);
	int rc = cloud_open();
	#ifdef LIB_PRIMARY
	// Verify before the first byte even on a write straddling the old end.
	if (!rc && (pos + len > VOLUME_SIZE || write || pos == 8192)) rc = library_guard();
#endif
	uint8_t *bytes = buf;
	while (!rc && len) {
		uint32_t sec;
#ifdef LIB_PRIMARY
		if (pos >= VOLUME_SIZE) {
			sec = library_sector(pos);
			if (sec < LIB_DATA || sec >= LIB_LIMIT) { rc = -EPERM; break; }
		} else
#endif
		{
		uint32_t base = cloud_block(pos / 4096);
		if (!base || base >= B_COUNT / 8 || base == FILE_BLOCK || base == FILE_BLOCK + 1) {
			rc = -EPERM;
			break;
		}
		sec = base * 8 + (pos % 4096) / 512;
		}
		size_t n = MIN(len, 512 - pos % 512);
		if (!write || n != 512) {
			rc = sector(sec, block, false);
		}
		if (rc) {
			break;
		}
		if (write) {
			memcpy((uint8_t *)block + pos % 512, bytes, n);
			cloud_permit = sec;
			rc = sector(sec, block, true);
			cloud_permit = UINT32_MAX;
		} else {
			memcpy(bytes, (uint8_t *)block + pos % 512, n);
		}
		len -= n;
		bytes += n;
		pos += n;
	}
	rc = finish(rc);
	k_mutex_unlock(&disk_lock);
	return rc;
}
// Dedicated domain and origin binding. This is separate from the Wi-Fi vault.
int cloud_token(char *token, size_t cap, bool write)
{
	if (cap < 2 || cap > PLAIN - 16) {
		return -EINVAL;
	}
	k_mutex_lock(&disk_lock, K_FOREVER);
	int rc = cloud_open();
	const uint32_t first = cloud_block(0) * 8 + 1;
	if (!rc && write) {
		scrub(plain, PLAIN);
		scrub(cipher, sizeof(cipher));
		memcpy(plain, CLOUD_BINDING, 16);
		memcpy(plain + 16, token, cap);
		rc = wrap_domain(true, plain, cipher, "ZMarkable-RMF001");
		for (int i = 0; i < 3 && !rc; i++) {
			cloud_permit = first + i;
			rc = sector(first + i, cipher + i * 128, true);
			cloud_permit = UINT32_MAX;
		}
	}
	for (int i = 0; i < 3 && !rc; i++) {
		rc = sector(first + i, cipher + i * 128, false);
	}
	if (!rc) {
		bool empty = true;
		for (size_t i = 0; i < sizeof(cipher) / sizeof(*cipher); i++) {
			if (cipher[i]) {
				empty = false;
			}
		}
		rc = empty ? -ENOENT : wrap_domain(false, cipher, plain, "ZMarkable-RMF001");
	}
	if (!rc &&
	    (memcmp(plain, CLOUD_BINDING, 16) || !plain[16] || !memchr(plain + 16, 0, cap))) {
		rc = -EBADMSG;
	}
	if (!rc && write && memcmp(plain + 16, token, cap)) {
		rc = -EIO;
	}
	if (!rc && !write) {
		memcpy(token, plain + 16, cap);
	}
	rc = finish(rc);
	k_mutex_unlock(&disk_lock);
	return rc;
}


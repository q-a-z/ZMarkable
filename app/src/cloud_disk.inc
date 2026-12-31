#include "library_span.h"
#ifdef FERRARI_LIBRARY_MAP
#include "library_guard.inc"
#define LIB_PRIMARY
#endif
#define VOLUME_SIZE LIB_BASE_BYTES
#include "cloud_volume.inc"
#undef VOLUME_SIZE
#undef LIB_PRIMARY
#ifdef FERRARI_CLOUD_ALT
#include "cloud_alt.h"
extern char alt_binding[16];
#undef CLOUD_BINDING
#undef CLOUD_MARKER
#undef CLOUD_INODE_BLOCK
#undef CLOUD_INODE_OFFSET
#define CLOUD_BINDING alt_binding
#define CLOUD_MARKER ALT_MARKER
#define CLOUD_INODE_BLOCK ALT_INODE_BLOCK
#define CLOUD_INODE_OFFSET ALT_INODE_OFFSET
#define VOLUME_SIZE 2097152u
#define cloud_extent alt_extent
#define cloud_io alt_io
#define cloud_token alt_token
#define cloud_open alt_open
#define cloud_block alt_block
#include "cloud_volume.inc"
#undef cloud_block
#undef cloud_open
#undef cloud_token
#undef cloud_io
#undef cloud_extent
#undef VOLUME_SIZE
#endif
#ifdef FERRARI_PDF_INK
#include "ink_map.h"
static uint32_t ink_block(uint32_t n)
{
	for (int i = 0; i < sys_get_le16(ink_extent + 2); i++) {
		const uint8_t *e = ink_extent + 12 + i * 12;
		uint32_t delta = n - sys_get_le32(e);
		if (delta < sys_get_le16(e + 4)) {
			return sys_get_le32(e + 8) + delta;
		}
	}
	return 0;
}
static int ink_open(void)
{
	int rc = cloud_open();
	if (rc) {
		return rc;
	}
	rc = sector(INK_INODE_BLOCK * 8 + INK_INODE_OFFSET / 512, block, false);
	if (rc) {
		return rc;
	}
	const uint8_t *p = (uint8_t *)block + INK_INODE_OFFSET % 512;
	if ((sys_get_le16(p) & 0xf03f) != 0x8000 || sys_get_le32(p + 4) != 8388608 ||
	    sys_get_le32(p + 108) != 0 || sys_get_le16(p + 26) != 1 ||
	    !(sys_get_le32(p + 32) & 0x80000) || memcmp(p + 40, ink_extent, 60)) {
		return -ESTALE;
	}
	for (int i = 0; i < 2; i++) {
		rc = sector(ink_block(i) * 8, block, false);
		if (rc) {
			return rc;
		}
		if (memcmp(block, INK_MARKER, 40)) {
			return -ESTALE;
		}
	}
	return 0;
}
int annotation_io(uint32_t pos, void *buf, size_t len, bool write)
{
	if (pos < 8192 || pos >= 8388608 || len > 8388608 - pos) {
		return -ERANGE;
	}
	k_mutex_lock(&disk_lock, K_FOREVER);
	int rc = ink_open();
	uint8_t *bytes = buf;
	while (!rc && len) {
		uint32_t base = ink_block(pos / 4096);
		if (!base || base >= B_COUNT / 8 || base == FILE_BLOCK || base == FILE_BLOCK + 1) {
			rc = -EPERM;
			break;
		}
		for (int j = 0; j < sys_get_le16(cloud_extent + 2); ++j) {
			const uint8_t *e = cloud_extent + 12 + j * 12;
			if (base - sys_get_le32(e + 8) < sys_get_le16(e + 4)) {
				rc = -EPERM;
				break;
			}
		}
		if (rc) {
			break;
		}
		uint32_t sec = base * 8 + (pos % 4096) / 512;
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
#endif

/* Fault injection at the block I/O boundary, not a CAAM or TLS emulator. */
#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#include <CommonCrypto/CommonDigest.h>
#define BUILD_ASSERT(e)    _Static_assert(e, #e)
#define CLOUD_BINDING      "0123456789abcdef"
#define K_MUTEX_DEFINE(x)  int x
#define k_mutex_lock(x, y) ((void)(x))
#define k_mutex_unlock(x)  ((void)(x))
#define atomic_set(p, v)   (*(p) = (v))
#define MIN(a, b)          ((a) < (b) ? (a) : (b))
#define HTTP_GET           0
#define PSA_ALG_SHA_256    1
static int entries;
#ifndef TEST_MEDIA_SIZE
#define TEST_MEDIA_SIZE (16u << 20)
#endif
static unsigned char media[TEST_MEDIA_SIZE];
static int cloud_io(uint32_t pos, void *data, size_t len, bool write)
{
	assert(pos >= 8192 && pos + len <= sizeof(media));
	if (write) {
		memcpy(media + pos, data, len);
	} else {
		memcpy(data, media + pos, len);
	}
	return 0;
}
static int psa_hash_compute(int alg, const void *p, size_t n, uint8_t *out, size_t cap,
			    size_t *written)
{
	assert(alg == 1 && cap == 32);
	CC_SHA256(p, (CC_LONG)n, out);
	*written = 32;
	return 0;
}

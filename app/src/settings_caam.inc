// i.MX8MM CAAM job ring 1. U-Boot hands off an idle 4-entry queue.
// The SoC uses high word first for JR base registers, 32-bit job pointers.
// Input, output and descriptor stay in static, non-cacheable RAM.
#define PLAIN  1024
#define SEALED (PLAIN + 48)
static __nocache __aligned(64) struct {
	uint32_t in[4], out[8], desc[16];
	uint8_t src[SEALED], dst[SEALED];
} dma;
BUILD_ASSERT(CONFIG_KERNEL_VM_BASE == CONFIG_SRAM_BASE_ADDRESS);
static bool ready;
static uint32_t jr_result;
static void scrub(void *data, size_t size)
{
	volatile uint8_t *p = data;
	while (size--) {
		*p++ = 0;
	}
}
static int mode(void)
{
	if (!ring) {
		ring = ferrari_map_device(0x30902000, 4096);
	}
	return (sys_read32(ring + 0xfd4) >> 8) & 3;
}
static int init_ring(void)
{
	if (mode() != 1 && mode() != 2) {
		return -ENOTSUP;
	}
	if (ready) {
		return 0;
	}
	if (sys_read32(ring + 12) != 4 || sys_read32(ring + 0x14) != 4 || sys_read32(ring + 0x3c)) {
		return -EBUSY;
	}
	sys_write32(1, ring + 0x6c);
	int64_t end = k_uptime_get() + 100;
	while ((sys_read32(ring + 0x4c) & 12) == 4) {
		if (k_uptime_get() > end) {
			return -ETIMEDOUT;
		}
	}
	sys_write32(1, ring + 0x6c);
	while (sys_read32(ring + 0x6c) & 1) {
		if (k_uptime_get() > end) {
			return -ETIMEDOUT;
		}
	}
	memset(&dma, 0, sizeof(dma));
	sys_write32(0, ring);
	sys_write32((uintptr_t)dma.in, ring + 4);
	sys_write32(0, ring + 0x20);
	sys_write32((uintptr_t)dma.out, ring + 0x24);
	sys_write32(4, ring + 0x2c);
	sys_write32(4, ring + 12);
	sys_write32(sys_read32(ring + 0x54) | 1, ring + 0x54);
	ready = true;
	return 0;
}
static int wrap_domain(bool seal, const void *src, void *dst, const char *domain)
{
	int rc = init_ring();
	if (rc) {
		return rc;
	}
	unsigned a = seal ? PLAIN : SEALED, b = seal ? SEALED : PLAIN;
	uint32_t *d = dma.desc;
	d[0] = 0xb080000b; // job header, 11 words
	d[1] = 0x04800010; // immediate class 2 key modifier
	memcpy(d + 2, domain, 16);
	d[6] = 0xf0000000 | a;
	d[7] = (uintptr_t)dma.src;
	d[8] = 0xf8000000 | b;
	d[9] = (uintptr_t)dma.dst;
	d[10] = seal ? 0x870d0000 : 0x860d0000;
	unsigned in = sys_read32(ring + 0x5c) / 4, out = sys_read32(ring + 0x64) / 8;
	if (in >= 4 || out >= 4 || !sys_read32(ring + 0x14)) {
		return -EBUSY;
	}
	memcpy(dma.src, src, a);
	dma.in[in] = (uintptr_t)d;
	barrier_dsync_fence_full();
	sys_write32(1, ring + 0x1c);
	int64_t end = k_uptime_get() + 200;
	while (!sys_read32(ring + 0x3c)) {
		if (k_uptime_get() > end) {
			ready = false;
			rc = -ETIMEDOUT;
			goto done;
		}
	}
	barrier_dsync_fence_full();
	jr_result = dma.out[out * 2 + 1];
	if (dma.out[out * 2] != (uintptr_t)d || jr_result) {
		rc = -EBADMSG;
	} else {
		memcpy(dst, dma.dst, b);
	}
	sys_write32(1, ring + 0x34);
done:
	scrub(dma.src, sizeof(dma.src));
	scrub(dma.dst, sizeof(dma.dst));
	return rc;
}
static int wrap(bool seal, const void *src, void *dst)
{
	return wrap_domain(seal, src, dst, "ZMarkable-WiFi01");
}
static int selftest(void)
{
	static uint8_t sample[PLAIN], sealed[SEALED], back[PLAIN];
	for (int i = 0; i < PLAIN; i++) {
		sample[i] = (uint8_t)(i + 3);
	}
	int rc = wrap(true, sample, sealed);
	if (!rc) {
		rc = wrap(false, sealed, back);
	}
	if (!rc && memcmp(sample, back, PLAIN)) {
		rc = -EILSEQ;
	}
	if (!rc) {
		sealed[100] ^= 1;
		if (wrap(false, sealed, back) != -EBADMSG) {
			rc = -EACCES;
		}
	}
	return rc;
}

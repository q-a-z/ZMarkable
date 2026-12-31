// SPDX-License-Identifier: Apache-2.0
// Preserve the controller timing set by U-Boot. Restore the eMMC area
// selector after accessing the dedicated settings file in the user area.
#include "ferrari.h"
#include "settings_map.h"
#include <zephyr/kernel.h>
#include <zephyr/shell/shell.h>
#include <zephyr/sys/byteorder.h>
#include <string.h>
static K_MUTEX_DEFINE(disk_lock);
#ifdef FERRARI_CLOUD
#include "cloud_config.h"
static uint32_t cloud_permit = UINT32_MAX;
#else
#define cloud_permit UINT32_MAX
#endif
static uintptr_t host, ring;
#include <zephyr/sys/barrier.h>
#include "settings_caam.inc"
static uint32_t status, r1;
static uint32_t block[128];
static uint32_t content_permit = UINT32_MAX;
#include "emmc_wait.inc"
static int transfer_at(uint32_t off, uint32_t *buffer, bool write, bool ext, bool gpt)
{
	if (off >= B_COUNT || (gpt && (write || ext || (off != 1 && off != 2)))) {
		return -EPERM;
	}
	if (write && (ext || (off != content_permit && off != cloud_permit &&
			      !((off >= FILE_BLOCK * 8 + 1 && off <= FILE_BLOCK * 8 + 7) ||
				(off >= FILE_BLOCK * 8 + 9 && off <= FILE_BLOCK * 8 + 14))))) {
		return -EPERM;
	}
	if (wait_idle(7, 100, -EBUSY)) return -EBUSY;
	uint32_t mix = sys_read32(host + 0x48);
	sys_write32(0, host + 0x38);
	sys_write32(0x117f0033, host + 0x34);
	sys_write32(UINT32_MAX, host + 0x30);
	sys_write32(0x00010200, host + 4);
	sys_write32(0x00800080, host + 0x44);
	sys_write32((mix & ~0xf7u) | (write ? 0 : 16), host + 0x48);
	sys_write32(ext ? 0 : gpt ? off : B_START + off, host + 8);
	sys_write32(((ext ? 8u : write ? 24u : 17u) << 24) | 0x003a0000, host + 12);
	int rc = wait_irq(1);
	if (rc) {
		return rc;
	}
	r1 = sys_read32(host + 16);
	if (r1 & 0x7dffe008) {
		return -EBADMSG;
	}
	rc = wait_irq(write ? 16 : 32);
	if (rc) {
		return rc;
	}
	for (int i = 0; i < 128; i++) {
		if (write) {
			sys_write32(buffer[i], host + 32);
		} else {
			buffer[i] = sys_read32(host + 32);
		}
	}
	rc = wait_irq(2);
	return rc ? rc : (r1 & 0x80000000) ? -ERANGE : 0;
}
static int transfer(uint32_t off, uint32_t *buffer, bool write, bool ext)
{
	return transfer_at(off, buffer, write, ext, false);
}
#ifdef FERRARI_LIBRARY_MAP
static int gpt_read(unsigned lba)
{
	return transfer_at(lba, block, false, false, true);
}
#endif
static uint32_t sectors, part;
static int sector(uint32_t off, uint32_t *buf, bool write)
{
	return transfer(off, buf, write, false);
}
// Switch only volatile PARTITION_ACCESS; leave BOOT_PARTITION_ENABLE=B.
static int access_area(uint32_t value)
{
	if (value != 16 && value != 17) {
		return -EINVAL;
	}
	if (wait_idle(7, 100, -EBUSY)) return -EBUSY;
	sys_write32(UINT32_MAX, host + 0x30);
	sys_write32(0x03b30000 | (value << 8), host + 8);
	sys_write32(0x061b0000, host + 12);
	int rc = wait_irq(1);
	if (rc) {
		return rc;
	}
	r1 = sys_read32(host + 16);
	if (r1 & 0xfdffe088) {
		return -EBADMSG;
	}
	rc = wait_idle(7, 500, -ETIMEDOUT);
	if (rc) return rc;
	rc = transfer(0, block, false, true);
	if (rc) {
		return rc;
	}
	return ((uint8_t *)block)[179] == value ? 0 : -EIO;
}
static bool restore, forced_clock;
static uint32_t first_timeouts, recovered_reads;
static int64_t last_disk_end;
// Give the card clocks before the first EXT_CSD read after idle. The disk
// mutex covers this scope through finish(). Preserve U-Boot timing and gating.
static int first_read(void)
{
 const uint32_t force = BIT(8);
 uint32_t vendor = sys_read32(host + 0xc0);
 forced_clock = !(vendor & force);
 if (forced_clock) sys_write32(vendor | force, host + 0xc0);
 if (k_uptime_get() - last_disk_end > 1000) k_busy_wait(1000);
 int rc = transfer(0, block, false, true);
 if (rc != -ETIMEDOUT && rc != -EBUSY) return rc;
 first_timeouts++;
 // Only reset command/data lines on a failed read. Never retry a write
 // or partition selection. Keep the rest of the controller state intact.
 const uint32_t reset = BIT(25) | BIT(26);
 sys_write32(sys_read32(host + 0x2c) | reset, host + 0x2c);
 int64_t deadline = k_uptime_get() + 100;
 while (sys_read32(host + 0x2c) & reset)
  if (k_uptime_get() >= deadline) return rc;
 k_busy_wait(1000);
 rc = transfer(0, block, false, true);
 if (!rc) recovered_reads++;
 return rc;
}
static int verify_file(void)
{
	if (!host) {
		host = ferrari_map_device(0x30b40000, 4096);
	}
	int rc = first_read();
	if (rc == -ERANGE) {
		rc = transfer(0, block, false, true);
	}
	if (rc) {
		return rc;
	}
	part = ((uint8_t *)block)[179];
	sectors = block[53];
	if ((part != 16 && part != 17) || sectors < B_START + B_COUNT) {
		return -EPERM;
	}
	restore = part == 17;
	if (restore) {
		rc = access_area(16);
		if (rc) {
			return rc;
		}
	}
	rc = sector(2, block, false);
	if (rc) {
		return rc;
	}
	uint8_t *b = (uint8_t *)block;
	if (sys_get_le16(b + 56) != 0xef53 || memcmp(b + 104, b_uuid, 16) ||
	    sys_get_le32(b + 24) != 2 || (sys_get_le32(b + 96) & 4) || sys_get_le16(b + 58) != 1) {
		return -EXDEV;
	}
	rc = sector(INODE_BLOCK * 8 + INODE_OFFSET / 512, block, false);
	if (rc) {
		return rc;
	}
	const uint8_t *p = b + INODE_OFFSET % 512;
	if ((sys_get_le16(p) & 0xf03f) != 0x8000 || sys_get_le32(p + 4) != 8192 ||
	    sys_get_le16(p + 26) != 1 || !(sys_get_le32(p + 32) & 0x80000) ||
	    sys_get_le32(p + 40) != 0x1f30a || sys_get_le16(p + 46) || sys_get_le32(p + 52) ||
	    sys_get_le32(p + 56) != 2 || sys_get_le32(p + 60) != FILE_BLOCK) {
		return -ESTALE;
	}
	for (int i = 0; i < 2; i++) {
		rc = sector((FILE_BLOCK + i) * 8, block, false);
		if (rc) {
			return rc;
		}
		if (memcmp(b, FILE_MARKER, 40)) {
			return -ENODATA;
		}
	}
	return 0;
}
#include "preferences.inc"
static uint8_t plain[PLAIN] __aligned(8);
static uint32_t cipher[384];
static int disk_error, crypto_error, restore_error;
static uint32_t loaded;
static int finish(int rc)
{
	restore_error = restore ? access_area(17) : 0;
	restore = false;
 if (forced_clock) sys_write32(sys_read32(host + 0xc0) & ~BIT(8), host + 0xc0);
 forced_clock = false;
 last_disk_end = k_uptime_get();
 scrub(plain, sizeof(plain));
	scrub(cipher, sizeof(cipher));
	return rc ? rc : restore_error;
}
static int record(int bank, bool write)
{
	for (unsigned i = 0; i < 3; i++) {
		int rc = sector((FILE_BLOCK + bank) * 8 + 1 + i, cipher + i * 128, write);
		if (rc) {
			return rc;
		}
	}
	return 0;
}
#include "launcher.inc"
#include "settings_records.inc"
#include "access_disk.inc"
#ifdef FERRARI_CONTENT
#include "content.inc"
#endif
#ifdef FERRARI_CLOUD
#include "cloud_disk.inc"
#if defined(FERRARI_LIBRARY_MAP) && defined(FERRARI_CONTENT)
#include "screenshots.inc"
#endif
#endif
int prefs_setup(uint8_t *record, int write)
{
	if (atomic_get(&storage) <= 0) return -EIO;
	k_mutex_lock(&prefs_lock, K_FOREVER);
	if (!write) {
		memcpy(record, config.setup, sizeof(config.setup));
	} else if (memcmp(record, config.setup, sizeof(config.setup))) {
		memcpy(config.setup, record, sizeof(config.setup));
		changed();
	}
	k_mutex_unlock(&prefs_lock);
	return 0;
}

static void storage_thread(void *a, void *b, void *c)
{
	crypto_error = selftest();
	if (!crypto_error) {
		disk_error = load_config();
	}
	if (crypto_error || disk_error) {
		atomic_set(&storage, -1);
		return;
	}
	// Invalidate an old ticket before this B session accepts input.
	if (launcher_ticket(false)) {
		atomic_set(&storage,-1);
		return;
	}
	loaded = config.sequence;
	if (!loaded) {
		memcpy(config.setup, "ZSA1", 4);
		config.setup[4] = 1;
		// First boot initializes the authenticated container, without any profiles.
		disk_error = persist();
		if (!disk_error && config.valid) disk_error = launcher_ticket(false);
		if (disk_error) {
			atomic_set(&storage, -1);
			return;
		}
	}
	if (config.valid) {
		rust_prefs_load(config.options, sizeof(config.options));
	}
	launcher_publish();
	atomic_set(&storage, 1);
	for (;;) {
		k_sem_take(&changes, K_FOREVER);
		k_sleep(K_MSEC(350));
		while (!k_sem_take(&changes, K_NO_WAIT)) {
		}
		k_mutex_lock(&disk_lock, K_FOREVER);
		disk_error = commit_changes();
		k_mutex_unlock(&disk_lock);
		if (disk_error) {
			return;
		}
	}
}
K_THREAD_DEFINE(zprefs, 8192, storage_thread, NULL, NULL, NULL, 5, 0, 100);
static int inspect(const struct shell *sh, size_t n, char **v)
{
	shell_print(sh, "vault faults=%u rc=%d cmd=%u mask=%x irq=%x state=%x late=%u waits=%u slow=%u maxwrite_ms=%u",
		    disk_faults, fault_rc, fault_cmd, fault_mask, fault_irq, fault_state,
		    late_irqs, idle_waits, slow_waits, longest_write_ms);
	int count = 0;
#ifdef FERRARI_CONTENT
 k_mutex_lock(&prefs_lock, K_FOREVER);
	shell_print(sh, "vault setup=%d", memcmp(config.setup,"ZSA1",4) ? -1 : config.setup[4]);
	k_mutex_unlock(&prefs_lock);
 shell_print(sh,"vault content=%u package=%u",rust_content_revision(),rust_ui_package());
#endif
	k_mutex_lock(&prefs_lock, K_FOREVER);
	uint32_t sequence = config.sequence;
	for (int i = 0; i < PROFILE_COUNT; i++) {
		count += !!config.profiles[i].len;
	}
	k_mutex_unlock(&prefs_lock);
	shell_print(sh,
		    "vault disk=%d crypto=%d restore=%d state=%d seq=%u profiles=%d loaded=%u "
		    "irq=%x r1=%x timeouts=%u recovered=%u",
		    disk_error, crypto_error, restore_error, prefs_state(), sequence, count, loaded,
		    status, r1, first_timeouts, recovered_reads);
	return 0;
}
SHELL_CMD_REGISTER(vault, NULL, "Settings storage status", inspect);

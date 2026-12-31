/* Use synthetic records. The fake envelope checks consistency only.
 * No host encryption, eMMC access or hardware key is involved. */
#define FERRARI_SETTINGS 1
#define k_sem_give(x)    ((void)(x))
#define atomic_set(p, v) exchange(p, v)
static int exchange(int *p, int v)
{
	int old = *p;
	*p = v;
	return old;
}
#include "profile_fixture.h"
#define ARRAY_SIZE(x) ((int)(sizeof(x) / sizeof((x)[0])))
#define scrub(p, n)   memset(p, 0, n)
static uint8_t plain[PLAIN];
static uint32_t cipher[384], banks[2][384];
static int launcher_default;
static int read_fault = -1, restore_fault, writes;
static bool corrupt, edit;
static int verify_file(void)
{
	return 0;
}
static int finish(int rc)
{
	scrub(plain, sizeof(plain));
	scrub(cipher, sizeof(cipher));
	return rc ? rc : restore_fault;
}
static void sys_put_le32(uint32_t n, uint8_t *p)
{
	for (int i = 0; i < 4; i++) {
		p[i] = n >> (8 * i);
	}
}
static int wrap(bool seal, const void *src, void *dst)
{
	const uint8_t *bytes = src;
	uint32_t sum = 1;
	for (int i = 0; i < PLAIN; i++) {
		sum = sum * 31 + bytes[i];
	}
	if (seal) {
		memcpy((uint8_t *)dst + PLAIN, &sum, 4);
	} else if (memcmp(bytes + PLAIN, &sum, 4)) {
		return -EBADMSG;
	}
	memcpy(dst, src, PLAIN);
	return 0;
}
static int record(int bank, bool write)
{
	assert(bank == 0 || bank == 1);
	if (write) {
		writes++;
		memcpy(banks[bank], cipher, sizeof(cipher));
		if (corrupt) {
			banks[bank][0] ^= 1;
		}
		if (edit) {
			edit = false;
			uint8_t opts[14] = {1};
			prefs_save(opts, sizeof(opts));
		}
	} else {
		if (bank == read_fault) {
			return -EIO;
		}
		memcpy(cipher, banks[bank], sizeof(cipher));
	}
	return 0;
}
#include "../app/src/settings_records.inc"
static void cold(void)
{
	config = (struct config){.version = 1};
	storage = revision = replace_backup = 0;
}
int main(void)
{
	assert(!load_config() && !config.sequence);
	assert(!persist() && config.sequence == 1);
	storage = 1;
	struct profile p = {.name = "Test",
			    .len = 4,
			    .auth = 3,
			    .length = 8,
			    .password = "12345678",
			    .automatic = 1},
		       out;
	assert(!profile_store(&p) && storage == 2);
	edit = true;
	assert(!commit_changes() && storage == 2 && config.sequence == 2);
	assert(!commit_changes() && storage == 1 && config.sequence == 3);
	cold();
	read_fault = 1;
	assert(load_config() == -EIO && !config.sequence && profile_read(0, &out) == -ENOENT);
	read_fault = -1;
	restore_fault = -EIO;
	assert(load_config() == -EIO && !config.sequence && profile_read(0, &out) == -ENOENT);
	restore_fault = 0;
	assert(!load_config() && config.sequence == 3 && prefs_value(0, 0) == 1);
	assert(!profile_read(0, &out) && !memcmp(&out, &p, sizeof(p)));
	storage = 1;
	assert(!profile_change(0, false));
	corrupt = true;
	assert(commit_changes() == -EBADMSG && storage == -1 && writes == 4);
	corrupt = false;
	cold();
	assert(!load_config() && config.sequence == 3);
	storage = 1;
	assert(!profile_change(0, true));
	assert(!commit_changes() && writes == 6 && storage == 1);
	banks[1][0] ^= 1;
	cold();
	assert(!load_config() && config.sequence == 4 && profile_read(0, &out) == -ENOENT);
	banks[0][0] ^= 1;
	cold();
	assert(load_config() == -EBADMSG && !config.sequence && writes == 6);
}

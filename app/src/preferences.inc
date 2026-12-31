// Accessed only by the radio worker and the display. Coalesce pending writes.
#include "preferences.h"
#include <errno.h>
static K_MUTEX_DEFINE(prefs_lock);
static K_SEM_DEFINE(changes, 0, 1);
static atomic_t revision, storage;
#ifdef FERRARI_SETTINGS
static atomic_t replace_backup;
#endif
struct config {
	uint32_t version, sequence;
	uint8_t options[14], valid;
	struct profile profiles[PROFILE_COUNT];
	// Extension in the previously unused tail of the sealed record.
	uint8_t setup[32];
};
static struct config config = {.version = 1};
BUILD_ASSERT(sizeof(config) <= PLAIN);
extern void rust_prefs_load(const uint8_t *, size_t);
static void changed(void)
{
	atomic_inc(&revision);
#ifdef FERRARI_SETTINGS
	if (atomic_get(&storage) > 0) {
		atomic_set(&storage, 2);
		k_sem_give(&changes);
	}
#endif
}
void prefs_save(const uint8_t *data, size_t len)
{
	if (len != sizeof(config.options)) {
		return;
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	if (config.valid && !memcmp(config.options, data, len)) {
		k_mutex_unlock(&prefs_lock);
		return;
	}
	memcpy(config.options, data, len);
	config.valid = 1;
	changed();
	k_mutex_unlock(&prefs_lock);
}
int prefs_value(int index, int fallback)
{
	k_mutex_lock(&prefs_lock, K_FOREVER);
	int v = config.valid && index >= 0 && (size_t)index < sizeof(config.options)
			? config.options[index]
			: fallback;
	k_mutex_unlock(&prefs_lock);
	return v;
}
int prefs_state(void)
{
	return atomic_get(&storage);
}
unsigned prefs_revision(void)
{
	return atomic_get(&revision);
}
int profile_read(int slot, struct profile *p)
{
	if (slot < 0 || slot >= PROFILE_COUNT) {
		return -EINVAL;
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	*p = config.profiles[slot];
	k_mutex_unlock(&prefs_lock);
	return p->len ? 0 : -ENOENT;
}
int profile_find(const uint8_t *name, size_t len, uint8_t auth)
{
	if (!len || len > 32) {
		return -EINVAL;
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	int slot = -ENOENT;
	for (int i = 0; i < PROFILE_COUNT; i++) {
		const struct profile *p = config.profiles + i;
		if (p->len == len && p->auth == auth && !memcmp(p->name, name, len)) {
			slot = i;
			break;
		}
	}
	k_mutex_unlock(&prefs_lock);
	return slot;
}
int profile_store(const struct profile *p)
{
	if (!p->len || p->len > 32 || p->length > 63) {
		return -EINVAL;
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	int i = profile_find(p->name, p->len, p->auth);
	if (i < 0) {
		for (i = 0; i < PROFILE_COUNT && config.profiles[i].len; i++) {
		}
	}
	if (i == PROFILE_COUNT) {
		i = -ENOSPC;
	} else if (memcmp(&config.profiles[i], p, sizeof(*p))) {
#ifdef FERRARI_SETTINGS
		if (config.profiles[i].len) {
			atomic_set(&replace_backup, 1);
		}
#endif
		config.profiles[i] = *p;
		changed();
	}
	k_mutex_unlock(&prefs_lock);
	return i;
}
int profile_change(int slot, bool remove)
{
	if (slot < 0 || slot >= PROFILE_COUNT) {
		return -EINVAL;
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	struct profile *p = config.profiles + slot;
	int rc = p->len ? 0 : -ENOENT;
	if (!rc) {
#ifdef FERRARI_SETTINGS
		// A fallback after a torn write must not re-enable a forgotten network.
		atomic_set(&replace_backup, 1);
#endif
		if (remove) {
			memset(p, 0, sizeof(*p));
		} else {
			p->automatic = !p->automatic;
		}
		changed();
	}
	k_mutex_unlock(&prefs_lock);
	return rc;
}

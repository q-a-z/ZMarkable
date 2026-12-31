#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#define PROFILE_COUNT 8
struct profile {
	uint8_t name[32], password[64], len, auth, length, automatic;
};
void prefs_save(const uint8_t *data, size_t len);
int profile_read(int slot, struct profile *p);
int profile_find(const uint8_t *name, size_t len, uint8_t auth);
int profile_store(const struct profile *p);
int profile_change(int slot, bool remove);
int prefs_state(void);
int prefs_value(int index, int fallback);
unsigned prefs_revision(void);

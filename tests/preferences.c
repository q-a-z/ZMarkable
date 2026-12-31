#include "profile_fixture.h"
struct wifi_scan_result {
	uint8_t ssid[32], ssid_length, security;
	int rssi;
};
static struct wifi_scan_result nets[] = {
	{.ssid = "Test", .ssid_length = 4, .security = 1, .rssi = -10},
	{.ssid = "Test", .ssid_length = 4, .security = 3, .rssi = -70},
	{.ssid = "Test", .ssid_length = 4, .security = 3, .rssi = -45},
	{.ssid = "Other", .ssid_length = 5, .security = 3, .rssi = -20},
};
static int wn = 4, called;
#define auth_mode(x) (x)
static void wipe_profile(struct profile *p)
{
	memset(p, 0, sizeof(*p));
}
static int radio_join(int i, const uint8_t *pw, int n)
{
	assert(i == 2 && n == 8 && !memcmp(pw, "12345678", 8));
	called++;
	return 0;
}
#include "../app/src/reconnect.inc"
enum {
	OFF,
	IDLE,
	SCANNING
};
static int wf, network_error, scans, scan_error;
static bool immediate;
#define atomic_set(p, v) (*(p) = (v))
static int scan_wifi(void)
{
	scans++;
	if (scan_error) {
		return scan_error;
	}
	wf = immediate ? IDLE : SCANNING;
	wn = immediate ? 4 : 0;
	return 0;
}
#include "../app/src/auto_join.inc"

static void test_boot(void)
{
	boot_auto_join();
	assert(!scans);
	storage = -1;
	boot_auto_join();
	assert(!scans);
	storage = 1;
	boot_auto_join();
	assert(scans == 1 && wf == SCANNING);
	auto_join_tick();
	auto_join_tick();
	assert(!called && begin_saved_scan(0) == -EBUSY);
	wn = 4;
	wf = IDLE;
	auto_join_tick();
	auto_join_tick();
	assert(called == 1);
	boot_auto_join();
	wf = -ETIMEDOUT;
	auto_join_tick();
	wf = IDLE;
	wn = 4;
	auto_join_tick();
	assert(called == 1);
	scan_error = -EIO;
	boot_auto_join();
	auto_join_tick();
	assert(called == 1 && network_error == -EIO);
	scan_error = 0;
	immediate = true;
	boot_auto_join();
	auto_join_tick();
	assert(called == 2 && scans == 4);
	assert(!profile_change(0, false));
	boot_auto_join();
	auto_join_tick();
	assert(scans == 4 && called == 2);
	assert(!begin_saved_scan(0));
	auto_join_tick();
	assert(called == 3);
	assert(!profile_change(0, false));
	called = 0;
}
int main(void)
{
	struct profile p = {.name = "Test",
			    .len = 4,
			    .auth = 3,
			    .length = 8,
			    .password = "12345678",
			    .automatic = 1},
		       out;
	assert(profile_find(p.name, 4, 3) < 0);
	assert(profile_store(&p) == 0);
	assert(profile_find(p.name, 4, 1) < 0);
	assert(profile_find(p.name, 3, 3) < 0);
	assert(profile_find(p.name, 4, 3) == 0);
	test_boot();
	assert(reconnect(-1) == 0 && called == 1);
	assert(profile_change(0, false) == 0);
	assert(reconnect(-1) == -ENOENT && called == 1);
	assert(reconnect(0) == 0 && called == 2);
	wn = 1;
	assert(reconnect(0) == -ENOENT && called == 2);
	assert(!profile_read(0, &out) && !out.automatic);
	assert(profile_store(&p) == 0);
	for (int i = 1; i < 8; i++) {
		p.name[3] = '0' + i;
		assert(profile_store(&p) == i);
	}
	p.name[3] = '9';
	assert(profile_store(&p) == -ENOSPC);
	assert(profile_change(3, true) == 0);
	assert(profile_read(3, &out) == -ENOENT);
	struct profile zero = {0};
	assert(!memcmp(&out, &zero, sizeof(out)));
	assert(profile_store(&p) == 3);
	assert(profile_change(8, true) == -EINVAL);
	p.len = 33;
	assert(profile_store(&p) == -EINVAL);
	assert(prefs_value(1, 9) == 9);
	uint8_t values[14] = {0, 1};
	prefs_save(values, 14);
	assert(prefs_value(1, 9) == 1);
	return 0;
}

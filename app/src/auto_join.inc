// Owned by the radio worker. Arm a request only after the driver accepted
// its scan. SCAN_DONE may already have fired when scan_wifi returns.
enum {
	NO_SCAN = -2,
	AUTO_PROFILE = -1
};
static int requested = NO_SCAN;

static int begin_saved_scan(int slot)
{
	if (requested != NO_SCAN || atomic_get(&wf) >= SCANNING) {
		return -EBUSY;
	}
	int rc = scan_wifi();
	if (!rc) {
		requested = slot;
	}
	return rc;
}

#if !defined(FERRARI_SCAN_ONLY) && !defined(FERRARI_WIFI_ONCE)
static void boot_auto_join(void)
{
	if (prefs_state() <= 0) {
		return;
	}
	for (int i = 0; i < PROFILE_COUNT; i++) {
		struct profile p = {0};
		bool use = !profile_read(i, &p) && p.automatic;
		wipe_profile(&p);
		if (use) {
			int rc = begin_saved_scan(AUTO_PROFILE);
			if (rc) {
				atomic_set(&network_error, rc);
			}
			break;
		}
	}
}
#endif

static void auto_join_tick(void)
{
	int state = atomic_get(&wf);
	if (requested == NO_SCAN || state == SCANNING) {
		return;
	}
	int slot = requested;
	requested = NO_SCAN;
	if (state == IDLE) {
		int rc = reconnect(slot);
		if (rc && (slot >= 0 || rc != -ENOENT)) {
			atomic_set(&network_error, rc);
		}
	}
}

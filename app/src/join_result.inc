// Passwords stay on the worker side of the Rust ABI.
static struct profile candidate;
static bool joining;
static atomic_t active = -1;
static atomic_t network_error;
static void wipe_profile(struct profile *p)
{
	for (size_t i = 0; i < sizeof(*p); i++) {
		((volatile uint8_t *)p)[i] = 0;
	}
}
static void finish_join(void)
{
	int state = atomic_get(&wf);
	if (joining && state != CONNECTING && state != CONNECTED) {
		if (state == IP) {
			atomic_set(&active, profile_store(&candidate));
			if (atomic_get(&active) < 0) {
				atomic_set(&network_error, atomic_get(&active));
			}
		}
		wipe_profile(&candidate);
		joining = false;
	}
	if (state < CONNECTED) {
		atomic_set(&active, -1);
	}
}
static int start_join(void)
{
	if (choice >= 0 && choice < atomic_get(&wn)) {
		const struct wifi_scan_result *n = nets + choice;
		wipe_profile(&candidate);
		candidate.len = MIN(n->ssid_length, 32);
		candidate.auth = auth_mode(n->security);
		memcpy(candidate.name, n->ssid, candidate.len);
		candidate.length = length;
		memcpy(candidate.password, secret, length);
		struct profile old = {0};
		int ix = profile_find(candidate.name, candidate.len, candidate.auth);
		candidate.automatic = profile_read(ix, &old) ? 1 : old.automatic;
		wipe_profile(&old);
	}
	int rc = join();
	joining = !rc;
	if (rc) {
		wipe_profile(&candidate);
	}
	forget();
	return rc;
}

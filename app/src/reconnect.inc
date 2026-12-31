static int match_saved(int slot)
{
	int best = -1;
	for (int i = 0; i < atomic_get(&wn); i++) {
		const struct wifi_scan_result *n = nets + i;
		int index = profile_find(n->ssid, n->ssid_length, auth_mode(n->security));
		if (index < 0 || (slot >= 0 && index != slot)) {
			continue;
		}
		struct profile p = {0};
		bool use = !profile_read(index, &p) && (slot >= 0 || p.automatic);
		wipe_profile(&p);
		if (use && (best < 0 || n->rssi > nets[best].rssi)) {
			best = i;
		}
	}
	return best;
}
static int reconnect(int slot)
{
	int i = match_saved(slot);
	if (i < 0) {
		return -ENOENT;
	}
	const struct wifi_scan_result *n = nets + i;
	int index = profile_find(n->ssid, n->ssid_length, auth_mode(n->security));
	struct profile p = {0};
	int rc = profile_read(index, &p);
	if (!rc) {
		rc = radio_join(i, p.password, p.length);
	}
	wipe_profile(&p);
	return rc;
}

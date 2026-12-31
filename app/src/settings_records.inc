static int load_config(void)
{
	int rc = verify_file();
	if (rc) {
		return finish(rc);
	}
	// Publish only after both banks and the area restore have succeeded.
	static struct config best;
	scrub(&best, sizeof(best));
	bool used = false;
	for (int bank = 0; bank < 2; bank++) {
		rc = record(bank, false);
		if (rc) {
			break;
		}
		bool empty = true;
		for (int i = 0; i < ARRAY_SIZE(cipher); i++) {
			if (cipher[i]) {
				empty = false;
			}
		}
		if (empty) {
			continue;
		}
		used = true;
		if (wrap(false, cipher, plain)) {
			continue;
		}
		struct config candidate;
		memcpy(&candidate, plain, sizeof(candidate));
		if (candidate.version == 1 && candidate.sequence > best.sequence &&
		    (candidate.sequence & 1) == bank) {
			best = candidate;
		}
		scrub(&candidate, sizeof(candidate));
	}
	if (!rc && used && !best.sequence) {
		rc = -EBADMSG;
	}
	rc = finish(rc);
	if (!rc && best.sequence) {
		k_mutex_lock(&prefs_lock, K_FOREVER);
		config = best;
		k_mutex_unlock(&prefs_lock);
	}
	scrub(&best, sizeof(best));
	return rc;
}
static int persist(void)
{
	int rc = verify_file();
	if (rc) {
		return finish(rc);
	}
	const uint32_t next = config.sequence + 1;
	if (!next) {
		return finish(-EOVERFLOW);
	}
	k_mutex_lock(&prefs_lock, K_FOREVER);
	memcpy(plain, &config, sizeof(config));
	k_mutex_unlock(&prefs_lock);
	sys_put_le32(next, plain + offsetof(struct config, sequence));
	rc = wrap(true, plain, cipher);
	if (!rc) {
		rc = record(next & 1, true);
	}
	if (!rc) {
		rc = record(next & 1, false);
	}
	if (!rc) {
		static uint8_t check[PLAIN];
		rc = wrap(false, cipher, check);
		if (!rc && memcmp(check, plain, PLAIN)) {
			rc = -EIO;
		}
		scrub(check, sizeof(check));
	}
	if (!rc) {
		k_mutex_lock(&prefs_lock, K_FOREVER);
		config.sequence = next;
		k_mutex_unlock(&prefs_lock);
	}
	return finish(rc);
}
static int commit_changes(void)
{
	unsigned version = prefs_revision();
	bool mirror = atomic_set(&replace_backup, 0);
	int rc = persist();
	// Replace the other authenticated record too, only after readback succeeds.
	if (!rc && mirror) {
		rc = persist();
	}
	// Serialize the ready transition with changed() in the editing thread.
	k_mutex_lock(&prefs_lock, K_FOREVER);
	if (rc) {
		atomic_set(&storage, -1);
	} else if (version == prefs_revision()) {
		atomic_set(&launcher_default, config.valid && (config.options[8] >> 4)==1 ? 2 : 1);
		atomic_set(&storage, 1);
	}
	k_mutex_unlock(&prefs_lock);
	return rc;
}

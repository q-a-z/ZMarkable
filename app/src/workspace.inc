// Display-owned local records. The tail of each catalog bank is outside
// both the catalog's maximum serialized size and the file object arena.
#define UI_LEN 16384u
#define UI_POS(bank) (8192u + ((bank) + 1u) * BANK - UI_LEN - 512u)
BUILD_ASSERT(sizeof(struct catalog) + 1024 + UI_LEN <= BANK);
static struct ui_record {
	uint32_t generation;
	char binding[16];
	uint8_t bytes[UI_LEN];
} ui_buffer;
static uint32_t ui_sequence;
static bool ui_ready;
#ifdef __ZEPHYR__
static atomic_t ui_restored;
#endif

int workspace_load(uint8_t *dst, size_t n)
{
	if (n != UI_LEN) return -EINVAL;
	ui_ready = false;
	ui_sequence = 0;
	bool used = false;
	for (unsigned b = 0; b < 2; b++) {
		struct stamp s;
		uint8_t hash[32];
		TRY(cloud_io(UI_POS(b), &s, sizeof(s), false));
		if (!s.seq && !s.size) continue;
		used = true;
		if (s.size != sizeof(ui_buffer) || s.seq <= ui_sequence || s.seq % 2 != b) continue;
		TRY(cloud_io(UI_POS(b) + 128, &ui_buffer, sizeof(ui_buffer), false));
		TRY(digest(&ui_buffer, sizeof(ui_buffer), hash));
		if (memcmp(hash, s.hash, 32) || ui_buffer.generation != s.seq ||
		    memcmp(ui_buffer.binding, CLOUD_BINDING, 16)) continue;
		memcpy(dst, ui_buffer.bytes, n);
		ui_sequence = s.seq;
	}
	if (used && !ui_sequence) return -EBADMSG;
	ui_ready = true;
#ifdef __ZEPHYR__
	atomic_set(&ui_restored, ui_sequence);
#endif
	return ui_sequence != 0;
}
int workspace_save(const uint8_t *src, size_t n)
{
	if (!ui_ready || n != UI_LEN || ui_sequence == UINT32_MAX) return -EINVAL;
	struct stamp s = {.seq = ui_sequence + 1, .size = sizeof(ui_buffer)}, check;
	uint32_t pos = UI_POS(s.seq % 2);
	ui_buffer.generation = s.seq;
	memcpy(ui_buffer.binding, CLOUD_BINDING, 16);
	memcpy(ui_buffer.bytes, src, n);
	TRY(digest(&ui_buffer, sizeof(ui_buffer), s.hash));
	TRY(cloud_io(pos + 128, &ui_buffer, sizeof(ui_buffer), true));
	TRY(cloud_io(pos + 128, &ui_buffer, sizeof(ui_buffer), false));
	TRY(digest(&ui_buffer, sizeof(ui_buffer), check.hash));
	if (memcmp(check.hash, s.hash, 32)) return -EIO;
	TRY(cloud_io(pos, &s, sizeof(s), true));
	TRY(cloud_io(pos, &check, sizeof(check), false));
	if (memcmp(&s, &check, sizeof(s))) return -EIO;
	ui_sequence = s.seq;
	return 0;
}
int workspace_id(uint32_t i, uint8_t *dst)
{
	k_mutex_lock(&db_lock, K_FOREVER);
	bool ok = i < db.n && db.docs[i].id[0];
	if (ok) {
		memset(dst, 0, 64);
		memcpy(dst, db.docs[i].id, strlen(db.docs[i].id));
	}
	k_mutex_unlock(&db_lock);
	return ok;
}

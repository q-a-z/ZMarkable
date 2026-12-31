#include "document_ink.h"
// The UI snapshots once, then the cloud worker projects the whole track.
static struct ink_track export_track;
static struct ink_sample note_copy[SAMPLE_CAP];
static unsigned note_size;
static const uint8_t pen_ids[] = {15, 17, 16, 14, 13, 12, 18, 21, 23};
void cloud_point(int x, int y, int width, int pressure, int tool, int start, int tone)
{
	// Indexed .rm v6 line colour, independent of the UI theme.
 static const uint8_t colors[] = {0, 1, 1, 5, 10, 6, 11, 7, 13};
 if (tool < 0 || tool > 9 || tone < 0 || tone >= 9) {
		return;
	}
	track_add((struct ink_sample){x,
						    y,
						    width,
						    MIN(255, pressure / 16),
						    tool == 9 ? 6 : pen_ids[tool],
						    start || !live_ink.count, colors[tone], 0});
}
void cloud_history(int mode)
{
	if (mode == 3 || mode == 4) {
		track_reset(mode == 4);
	} else if (mode == 0 && live_ink.count) {
		if(!redo_end)redo_end=live_ink.count;
		do {
			live_ink.count--;
		} while (live_ink.count && !live_ink.point[live_ink.count].start);
	} else if (mode == 1 && redo_end) {
		do {live_ink.count++;}while(live_ink.count<redo_end&&!live_ink.point[live_ink.count].start);
 if(live_ink.count==redo_end)redo_end=0;
	} else if (mode == 2 && redo_end) {
		live_ink.count++;
		redo_end = 0;
	}
}
static int note_part(int k, const char *id, const char *suffix, int n)
{
	if (n < 0 || n >= MAX_INDEX) {
		return -EFBIG;
	}
	struct entry *e = files + k;
	memset(e, 0, sizeof(*e));
	snprintf(e->name, sizeof(e->name), "%s%s", id, suffix);
	e->size = n;
	uint8_t hash[32];
	TRY(digest(buf, n, hash));
	hexstr(hash, e->hash);
	return object_write(e->hash, n);
}
static int make_note(void)
{
	TRY(track_export(&export_track,note_copy));
	note_size = export_track.count;
	work = db;
	if (work.n >= DOCS) {
		return -ENOSPC;
	}
	TRY(set_clock());
	char id[37], page[37], suffix[64];
	uint8_t author[16];
	TRY(make_uuid(id));
	TRY(make_uuid(page));
	if (sys_csrand_get(author, sizeof(author))) {
		return -EIO;
	}
	struct doc *d = work.docs + work.n++;
	memset(d, 0, sizeof(*d));
	strcpy(d->id, id);
	snprintf(d->title, sizeof(d->title), "ZMarkable note %.8s", id);
	long long ms = (long long)time(NULL) * 1000;
	int n = snprintf((char *)buf, MAX_INDEX,
			 "{\"fileType\":\"notebook\",\"orientation\":\"portrait\",\"pageCount\":1,"
			 "\"pages\":[\"%s\"],\"lastOpenedPage\":0,\"extraMetadata\":{},"
			 "\"textScale\":1,\"transform\":{\"m11\":1,\"m12\":0,\"m13\":0,\"m21\":0,"
			 "\"m22\":1,\"m23\":0,\"m31\":0,\"m32\":0,\"m33\":1}}",
			 page);
	TRY(note_part(0, id, ".content", n));
	n = snprintf((char *)buf, MAX_INDEX,
		     "{\"type\":\"DocumentType\",\"visibleName\":\"%s\",\"parent\":\"\","
		     "\"createdTime\":\"%lld\",\"lastModified\":\"%lld\",\"version\":1,\"pinned\":"
		     "false,\"deleted\":false,\"synced\":true}",
		     d->title, ms, ms);
	TRY(note_part(1, id, ".metadata", n));
	memcpy(buf, "Blank\n", 6);
	TRY(note_part(2, id, ".pagedata", 6));
	snprintf(suffix, sizeof(suffix), "/%s.rm", page);
	n = scene_encode(buf, MAX_INDEX, note_copy, note_size, author);
	TRY(note_part(3, id, suffix, n));
	TRY(tree(files, 4, d->local));
	n = encode_index((char *)buf, MAX_INDEX, false, files, 4, 3);
	TRY(n);
	TRY(object_write(d->local, n));
	return save_library();
}

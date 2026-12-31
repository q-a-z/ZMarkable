#include "cloud_fixture.h"
#define request(...) (-EIO)
#include "../app/src/cloud_store.inc"
#include "../app/src/workspace.inc"
int main(void)
{
	assert(!load_library() && !db.n);
	work = db;
	work.n = 1;
	strcpy(work.docs[0].id, "doc");
	strcpy(work.docs[0].title, "first");
	memcpy(buf, "abc", 3);
	const char hash[] = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
	assert(!object_write(hash, 3));
	assert(!save_library() && entries == 1);
	static uint8_t data[UI_LEN], id[64];
	assert(workspace_id(0, id) && !strcmp((char *)id, "doc") && !workspace_id(1, id));
	assert(!workspace_load(data, sizeof(data)));
	data[0] = 3;
	assert(!workspace_save(data, sizeof(data)));
	data[0] = 4;
	assert(!workspace_save(data, sizeof(data)));
	assert(workspace_load(data, sizeof(data)) == 1 && data[0] == 4);
	media[UI_POS(0) + 200] ^= 1;
	assert(workspace_load(data, sizeof(data)) == 1 && data[0] == 3);
	media[UI_POS(1) + 200] ^= 1;
	assert(workspace_load(data, sizeof(data)) == -EBADMSG);
	assert(workspace_save(data, sizeof(data)) < 0);
	strcpy(work.docs[0].title, "second");
	assert(!save_library() && db.seq == 2);
	memset(&db, 0, sizeof(db));
	memset(&work, 0, sizeof(work));
	assert(!load_library() && db.seq == 2 && !strcmp(db.docs[0].title, "second"));
	media[8192 + 512] ^= 1;
	assert(!load_library() && db.seq == 1 && !strcmp(db.docs[0].title, "first"));
	work = db;
	assert(object_read(hash, false, false) == 3);
	media[START] ^= 1;
	assert(object_read(hash, false, false) == -EBADMSG);
	assert(document_index(hash, false, &entries) < 0);
	assert(encode_index((char *)buf, MAX_INDEX, true, root_list, 0, 3) == 2);
	assert(verify_index(2, true,
			    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
			    &entries) == 0);
	assert(decide("a", "b", "a") == KEEP_LOCAL);
}

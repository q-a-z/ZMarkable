// Rebuild the view from cached document indexes. No network request or
// catalog migration is needed for a library downloaded by an older build.
#ifndef SYNC_POLICY
static uint32_t kinds[DOCS],parents[DOCS];
#endif
static uint32_t sizes[DOCS];
#include "reader_availability.h"
#include "web_title.h"
static char full_titles[DOCS][384];
static unsigned large_content;
static int describe(struct doc *d, uint32_t *kind, uint32_t *parent, uint32_t *bytes, uint8_t *offline)
{
	int fmt, n = document_index(d->local, false, &fmt);
	TRY(n);
	*offline = missing_body(d, n);
 full_titles[d-work.docs][0]=0;
	*kind = manifest_kind(d, n);
	for (int k = 0; k < n; k++) {
		*bytes += files[k].size;
		const char *name = files[k].name;
		if (member(d, name, ".content") && files[k].size > MAX_INDEX) {
			// Parent and folder status are in .metadata. A document without
			// a book body is a notebook, even when it has no ink yet.
			large_content++;
			if (!*kind) *kind = 2;
			continue;
		}
		if (!member(d, name, ".metadata") && !member(d, name, ".content")) {
			continue;
		}
		int len = object_read(files[k].hash, false, false);
		if (d->partial && (len == -ENOENT || len == -EFBIG)) {
			continue;
		}
		TRY(len);
		struct file_info {
			char *type, *fileType, *parent, *visibleName;
		};
		static const struct json_obj_descr fields[] = {
			JSON_OBJ_DESCR_PRIM(struct file_info, type, JSON_TOK_STRING),
			JSON_OBJ_DESCR_PRIM(struct file_info, fileType, JSON_TOK_STRING),
			JSON_OBJ_DESCR_PRIM(struct file_info, parent, JSON_TOK_STRING),JSON_OBJ_DESCR_PRIM(struct file_info, visibleName, JSON_TOK_STRING)};
		struct file_info info = {0};
		int64_t found = json_obj_parse((char *)buf, len, fields, 4, &info);
		if (found < 0) {
			continue;
		}
		if(member(d,name,".metadata")&&info.visibleName){
   display_title(full_titles[d-work.docs],384,info.visibleName,d->base[0]||d->remote[0]);
   display_title(d->title,sizeof d->title,full_titles[d-work.docs],0);
  }
  if (member(d, name, ".metadata") && info.parent && *info.parent) {
			for (uint32_t j = 0; j < work.n; j++) {
				if (!strcmp(work.docs[j].id, info.parent)) {
					*parent = j;
					break;
				}
			}
		}
		if (info.type && !strcmp(info.type, "CollectionType")) {
			*kind = 1;
		}
		if (info.fileType && *kind < BOOK_FB2) {
			if (!strcmp(info.fileType, "notebook")) {
				*kind = 2;
			}
			if (!strcmp(info.fileType, "pdf")) {
				*kind = 3;
			}
			if (!strcmp(info.fileType, "epub")) {
				*kind = 4;
			}
		}
	}
	return 0;
}
#include "catalog_snapshot.inc"

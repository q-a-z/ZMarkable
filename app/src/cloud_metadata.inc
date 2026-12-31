static int metadata(struct doc *d, int len)
{
	struct info {
		char *visibleName,*parent;
		bool pinned;
	};
	static const struct json_obj_descr fields[] = {
		JSON_OBJ_DESCR_PRIM(struct info, visibleName, JSON_TOK_STRING),
		JSON_OBJ_DESCR_PRIM(struct info, pinned, JSON_TOK_TRUE),
  JSON_OBJ_DESCR_PRIM(struct info,parent,JSON_TOK_STRING)};
	struct info info = {0};
	int64_t found = json_obj_parse((char *)buf, len, fields, 3, &info);
	if (found < 0 || !(found & 1) || !info.visibleName) {
		return -EBADMSG;
	}
	snprintf(d->title, sizeof(d->title), "%s", info.visibleName);
	d->pinned = info.pinned;
 if(d>=work.docs && d<work.docs+work.n){
  if(info.parent&&strlen(info.parent)>=64)return -EBADMSG;
  strcpy(incoming_parent[d-work.docs],info.parent?info.parent:"");
 }
	return 0;
}

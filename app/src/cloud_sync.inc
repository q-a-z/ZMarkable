#include "cloud_store.inc"
// One explicit, read-only pull. Never change persistent download rules.
static unsigned checked_parts, largest_part;
static bool member(const struct doc *d, const char *name, const char *suffix)
{
	size_t n = strlen(d->id);
	return !strncmp(name, d->id, n) && !strcmp(name + n, suffix);
}
static int download(struct doc *d, const struct entry *e, bool use,int pass)
{
	int version;
	int n = document_index(e->hash, true, &version);
	TRY(n);
	if ((uint32_t)n != e->count) {
		return -EBADMSG;
	}
	if (use && !pass) {
		d->partial = 0;
	}
	{
#ifdef SYNC_POLICY
  bool body=pass && (pull_all || fetch_body(d,n));
#endif
		for (int i = 0; i < n; i++) {
			struct entry *p = files + i;
			bool meta = member(d, p->name, ".metadata");
			if (meta != (pass == 0)) {
				continue;
			}
			#ifdef SYNC_POLICY
   if(!meta){
    uint8_t key[32];TRY(unhex(p->hash,key));
    if(!lookup(key)&&(!body||p->size>END-work.tail||END-work.tail-p->size<1024u*reserves[OPT(9)])){
     if(use)d->partial=1;
     continue;
    }
   }
#endif
   if (!meta && p->size > MAX_INDEX) {
				int rc = stream_object(p);
				if (rc == -ENOSPC) {
					if (use) {
						d->partial = 1;
					}
					continue;
				}
				TRY(rc);
				continue;
			}
			if (!meta && p->size > END - work.tail) {
    uint8_t key[32];TRY(unhex(p->hash,key));if(lookup(key))continue;
				if (use) {
					d->partial = 1;
				}
				continue;
			}
			int len = object_read(p->hash, false, true);
			TRY(len);
			if ((uint32_t)len != p->size) {
				return -EBADMSG;
			}
			if (meta && use) {
				TRY(metadata(d, len));
			}
		}
	}
	return 0;
}
static int reconcile(int count)
{
	bool seen[DOCS] = {0};
 int body_for[DOCS]={0};
#ifdef SYNC_POLICY
 memset(incoming_parent,0,sizeof(incoming_parent));
 for(unsigned i=0;i<db.n;i++)if(parents[i]<db.n)
  strcpy(incoming_parent[i],db.docs[parents[i]].id);
#endif
	for (int i = 0; i < count; i++) {
		#ifdef SYNC_POLICY
  if(atomic_get(&cancel_sync))return -ECANCELED;
#endif
  progress(i, count);
		struct entry *e = root_list + i;
		if (strlen(e->name) >= sizeof(work.docs[0].id)) {
			return -ENAMETOOLONG;
		}
		uint32_t j = 0;
		while (j < work.n && strcmp(work.docs[j].id, e->name)) {
			j++;
		}
		if (j == work.n) {
			if (work.n == DOCS) {
				return -ENOSPC;
			}
			work.n++;
			memset(work.docs + j, 0, sizeof(struct doc));
			strcpy(work.docs[j].id, e->name);
		}
		seen[j] = true;
		struct doc *d = work.docs + j;
		enum decision pick = decide(d->base, d->local, e->hash);
		if (pull_all && pick == CONFLICT) return -EEXIST;
		if (pull_all || strcmp(d->remote, e->hash) || d->partial) {
			TRY(download(d, e, pick == TAKE_REMOTE,0));
   if(pull_all || pick!=KEEP_LOCAL)body_for[j]=i+1;
		}
		strcpy(d->remote, e->hash);
		d->conflict = pick == CONFLICT;
		if (pick == TAKE_REMOTE) {
			strcpy(d->local, e->hash);
			strcpy(d->base, e->hash);
		}
	}
	for (uint32_t j = 0; j < work.n; j++) {
		if(body_for[j]){TRY(download(work.docs+j,root_list+body_for[j]-1,!work.docs[j].conflict,1));}
  if (pull_all && body_for[j]) {
			// Check every reference in the remote manifest, including cached objects.
			const struct entry *e = root_list + body_for[j] - 1;
			for (unsigned k = 0; k < e->count; k++) {
				uint8_t key[32];
				TRY(unhex(files[k].hash, key));
				struct object *o = lookup(key);
				if (!o) return -ENOSPC;
				if (o->len != files[k].size) return -EBADMSG;
				checked_parts++;
				if (o->len > largest_part) largest_part = o->len;
			}
			progress(j+1, work.n);
		}
  if (!seen[j]) {
			struct doc *d = work.docs + j;
			d->remote[0] = 0;
			d->conflict = d->base[0] != 0;
		}
	}
	return 0;
}
static int upload(const char *hash, int len)
{
	char url[96];
	snprintf(url, sizeof(url), "/sync/v3/files/%s", hash);
	return request(HTTP_PUT, url, user, buf, len, false, scratch, sizeof(scratch));
}
static int publish(int count, int version, int64_t generation)
{
	for (uint32_t i = 0; i < work.n; i++) {
		if (work.docs[i].conflict) {
			return -EEXIST;
		}
	}
	bool sent[DOCS]={0};
 bool changed = false;
	for (uint32_t i = 0; i < work.n; i++) {
		struct doc *d = work.docs + i;
		#ifdef SYNC_POLICY
  if(!send_doc(i))continue;
#endif
  if (!strcmp(d->local, d->remote)) {
			continue;
		}
		int j = 0;
		while (j < count && strcmp(root_list[j].name, d->id)) {
			j++;
		}
		bool created = !d->base[0] && !d->remote[0] && j == count;
		if (created) {
			if (count >= DOCS) {
				return -ENOSPC;
			}
			while (j > 0 && strcmp(root_list[j - 1].name, d->id) > 0) {
				root_list[j] = root_list[j - 1];
				j--;
			}
			memset(root_list + j, 0, sizeof(*root_list));
			strcpy(root_list[j].name, d->id);
			count++;
		}
		if (j == count || strcmp(d->base, root_list[j].hash) || d->partial) {
			return -ESTALE;
		}
		step(8);
		int fmt, n = document_index(d->local, false, &fmt);
		TRY(n);
		uint64_t size = 0;
		for (int k = 0; k < n; k++) {
			// Large local objects can only originate in verified server downloads.
			// A duplicate refers to that same content-addressed blob.
			if (files[k].size > MAX_INDEX && !member(d, files[k].name, ".metadata")) {
				uint8_t key[32];
				TRY(unhex(files[k].hash, key));
				struct object *existing = lookup(key);
				if (!existing || existing->len != files[k].size) {
					return -ENOENT;
				}
				size += files[k].size;
				continue;
			}
			int len = object_read(files[k].hash, false, false);
			TRY(len);
			if (files[k].size != (uint32_t)len) {
				return -EBADMSG;
			}
			size += len;
			if (created || member(d, files[k].name, ".metadata")) {
				TRY(upload(files[k].hash, len));
			}
		}
		int len = object_read(d->local, true, false);
		TRY(len);
		TRY(upload(d->local, len));
		strcpy(root_list[j].hash, d->local);
		root_list[j].count = n;
		root_list[j].size = size;
		sent[i]=true;
  changed = true;
	}
	if (!changed) {
		return 0;
	}
	char next[65];
	TRY(tree(root_list, count, next));
	int len = encode_index((char *)buf, MAX_INDEX, true, root_list, count, version);
	TRY(len);
	TRY(upload(next, len));
	char body[196];
	len = snprintf(body, sizeof(body),
		       "{\"hash\":\"%s\",\"generation\":%lld,\"broadcast\":true}", next,
		       (long long)generation);
	#ifdef SYNC_POLICY
 if(atomic_get(&cancel_sync))return -ECANCELED;
 committing=true;
#endif
 TRY(request(HTTP_PUT, "/sync/v3/root", user, body, len, true, buf, MAX_INDEX));
	int64_t now;
	char readback[65];
	TRY(get_root(readback, &now));
	if (now <= generation || strcmp(next, readback)) {
		return -ESTALE;
	}
	for (uint32_t i = 0; i < work.n; i++) {
		struct doc *d = work.docs + i;
		if(!sent[i])continue;
  strcpy(d->base, d->local);
		strcpy(d->remote, d->local);
	}
	return save_library();
}
static int sync_library(void)
{
	char hash[65], check[65], url[96];
	int64_t gen, again;
	TRY(get_root(hash, &gen));
	snprintf(url, sizeof(url), "/sync/v3/files/%s", hash);
	int len = request(HTTP_GET, url, user, NULL, 0, false, buf, MAX_INDEX);
	TRY(len);
	int v, n = verify_index(len, true, hash, &v);
	TRY(n);
	work = db;
	step(7);
	if (pull_all) {
		checked_parts = largest_part = 0;
		if (!read_only) return -EPERM;
	}
	TRY(reconcile(n));
	progress(n, n);
	TRY(get_root(check, &again));
	if (again != gen || strcmp(check, hash)) {
		return -ESTALE;
	}
	if (memcmp(&db, &work, db_size(&work))) {
		TRY(save_library());
	}
	#ifdef SYNC_POLICY
 for(unsigned i=0;i<work.n;i++)if(work.docs[i].conflict)return -EEXIST;
#endif
 return read_only ? 0 : publish(n, v, gen);
}

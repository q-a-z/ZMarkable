// The physical note key stays stable when moving a draft into Library.
// A catalog operation may only touch a note, never a PDF or cloud object.
enum note_operation { NOTE_RENAME=1, NOTE_PIN, NOTE_DUPLICATE, NOTE_SAVE, NOTE_DELETE };
struct note_row_info { uint32_t bytes; struct note_label label; };
struct note_list {
	uint32_t revision, drafts, saved;
	struct note_row_info row[NOTE_SLOTS];
};
_Static_assert(sizeof(struct note_list)==12+52*NOTE_SLOTS,"Rust note ABI");
static const uint8_t flat_tag[32]="ZMarkable local draft v1";
static int note_index(unsigned slot)
{
	for(unsigned i=0;i<LAYER_MAX;i++){
		const struct layer_entry *e=&current_dir.pages[i];
		if(e->len && e->key[31]==slot &&
		   (!memcmp(e->key,flat_tag,31)||!memcmp(e->key,canvas_tag,31))) return i;
	}
	return -ENOENT;
}
static int read_notes(struct note_list *out)
{
	TRY(layer_init());
	memset(out,0,sizeof(*out));
	out->revision=current_dir.seq;
	for(unsigned slot=0;slot<NOTE_SLOTS;slot++){
		int i=note_index(slot);
		if(i<0) continue;
		struct note_label label=current_dir.notes[slot];
		if(label.saved>1 || label.pinned>1 || label.name[45]) return -EBADMSG;
		out->row[slot]=(struct note_row_info){current_dir.pages[i].len,label};
		if(label.saved) out->saved|=1u<<slot;
		else out->drafts|=1u<<slot;
	}
	return 0;
}
int notes_catalog(struct note_list *out)
{
	BITMAP_LOCK();
	int rc=read_notes(out);
	BITMAP_UNLOCK();
	return rc;
}
#ifndef __ZEPHYR__
static int notes_mask(void)
{
	struct note_list list;
	TRY(notes_catalog(&list));
	return list.drafts;
}
#endif
static int change_note(unsigned slot,unsigned revision,unsigned op,const char *name,unsigned len)
{
	if(slot>=NOTE_SLOTS) return -EINVAL;
	TRY(layer_init());
	if(current_dir.seq!=revision) return -ESTALE;
	int i=note_index(slot);
	TRY(i);
	const struct layer_entry *src=&current_dir.pages[i];
	struct note_label label=current_dir.notes[slot];
	if(label.saved && (op==NOTE_SAVE || op==NOTE_DELETE)) return -EPERM;
	if(op==NOTE_DUPLICATE || op==NOTE_SAVE){
		unsigned free_slot=NOTE_SLOTS, drafts=0, saved=0;
		for(unsigned j=0;j<NOTE_SLOTS;j++){
			if(note_index(j)<0){if(free_slot==NOTE_SLOTS)free_slot=j;}
			else if(current_dir.notes[j].saved) saved++;
			else drafts++;
		}
		if(op==NOTE_SAVE && saved>=LOCAL_LIMIT) return -ENOSPC;
		if(op==NOTE_DUPLICATE && (drafts>=DRAFT_LIMIT || free_slot==NOTE_SLOTS)) return -ENOSPC;
		// Verify the immutable source before changing its location or cloning it.
		bool canvas=!memcmp(src->key,canvas_tag,31);
		TRY(page_read(src,canvas?DOC_CANVAS:DOC_NOTE,false));
		if(op==NOTE_DUPLICATE){
			uint8_t key[32];
			memcpy(key,src->key,32);
			key[31]=free_slot;
			if(src->pos&1){
				struct page_footer h;
				unsigned at=src->len-sizeof(h);
				memcpy(&h,packed_layer+at,sizeof(h));
				h.revision=current_dir.seq+1;
				memcpy(h.key,key,32);
				memcpy(packed_layer+at,&h,sizeof(h));
			}
			struct note_label copy={0};
			if(label.name[0]) snprintf(copy.name,sizeof(copy.name),"Copy %02u - %.32s",free_slot+1,label.name);
			else snprintf(copy.name,sizeof(copy.name),"Copy %02u - Note %02u",free_slot+1,slot+1);
			TRY(layer_put(key,NULL,src->len,src->pos&1,free_slot,&copy,current_dir.paper[slot]));
			return (int)free_slot;
		}
	}
	temp_dir=current_dir;
	struct note_label *next=&temp_dir.notes[slot];
	switch(op){
	case NOTE_RENAME:
		if(!name||!len||len>=sizeof(next->name))return -EINVAL;
		for(unsigned j=0;j<len;j++)if(name[j]<32||name[j]>126)return -EINVAL;
		memset(next->name,0,sizeof(next->name));
		memcpy(next->name,name,len);
		break;
	case NOTE_PIN: next->pinned=!next->pinned;break;
	case NOTE_SAVE: next->saved=1;break;
	case NOTE_DELETE:
		temp_dir.paper[slot]=0;
		memset(next,0,sizeof(*next));
		memset(&temp_dir.pages[i],0,sizeof(temp_dir.pages[i]));
		break;
	default:return -EINVAL;
	}
	return directory_publish();
}
int notes_action(unsigned slot,unsigned revision,unsigned op,const char *name,unsigned len)
{
#ifdef __ZEPHYR__
	k_sem_take(&note_free,K_FOREVER);
#endif
	BITMAP_LOCK();
	int rc=change_note(slot,revision,op,name,len);
	BITMAP_UNLOCK();
#ifdef __ZEPHYR__
	if(rc==0 && op==NOTE_DELETE && slot==opened_note){
		// Invalidate both export sources for the last opened draft.
		opened_note=NOTE_SLOTS;
		track_reset(false);
		draft_forget();
	}
	thumb_valid=0;
	k_sem_give(&note_free);
#endif
	return rc;
}

// Serialize metadata-only updates with the bitmap writer. Never reseal an
// existing page: its pixels, camera and stroke log are independent of paper.
static int change_paper(unsigned slot,int value)
{
	if(slot>=NOTE_SLOTS || value < -1 || value>=255) return -EINVAL;
	TRY(layer_init());
	bool exists=note_index(slot)>=0;
	int old=exists ? current_dir.paper[slot] : 0;
	if(value==-1) return old;
	if(old==value) return 0;
	if(!exists){
		unsigned drafts=0;
		for(unsigned i=0;i<NOTE_SLOTS;i++)
			if(note_index(i)>=0 && !current_dir.notes[i].saved) drafts++;
		if(drafts>=DRAFT_LIMIT) return -ENOSPC;
		uint8_t key[32];
		memcpy(key,flat_tag,sizeof(key));
		key[31]=slot;
		memset(layer_verify,0,NOTE_PLANE);
		int len=seal_with_track(key,DOC_NOTE,layer_pack(layer_verify,NOTE_PLANE),NULL);
		TRY(len);
		if(!len) return -EIO;
		return layer_put(key,NULL,len,true,slot,&(struct note_label){0},value);
	}
	temp_dir=current_dir;
	temp_dir.paper[slot]=value;
	return directory_publish();
}
int notes_paper(unsigned slot,int value)
{
#ifdef __ZEPHYR__
	k_sem_take(&note_free,K_FOREVER);
#endif
	BITMAP_LOCK();
	int rc=change_paper(slot,value);
	BITMAP_UNLOCK();
#ifdef __ZEPHYR__
	k_sem_give(&note_free);
#endif
	return rc;
}

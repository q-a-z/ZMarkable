static int saved_track(unsigned slot,unsigned rev)
{
 if(slot>=NOTE_SLOTS)return -EINVAL;
 TRY(layer_init());
 if(current_dir.seq!=rev)return -ESTALE;
 if(!current_dir.notes[slot].saved)return -EPERM;
 int idx=note_index(slot);TRY(idx);
 const struct layer_entry *e=&current_dir.pages[idx];
 if(!(e->pos&1))return -ENOTSUP;
 int pixels=page_read(e,!memcmp(e->key,canvas_tag,31)?DOC_CANVAS:DOC_NOTE,false);
 TRY(pixels);
 struct page_footer h;
 memcpy(&h,packed_layer+e->len-sizeof(h),sizeof(h));
 if(h.incomplete||!h.points)return -ENOTSUP;
 unsigned size=h.runs*sizeof(struct ink_run);
 memcpy(export_track.run,packed_layer+pixels,size);
 memcpy(export_track.point,packed_layer+pixels+size,h.points*sizeof(struct ink_sample));
 for(unsigned i=0;i<h.runs;i++){
  struct ink_run *r=&export_track.run[i];
  if(!view_valid(r->view)||r->pad||r->first>=h.points||
     (i?r->first<=export_track.run[i-1].first:r->first!=0)||
     !export_track.point[r->first].start)return -EBADMSG;
 }
 export_track.count=h.points;export_track.runs=h.runs;export_track.incomplete=false;
 return 0;
}

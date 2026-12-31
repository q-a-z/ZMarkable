#include "cloud_ink_pdf.inc"
#include "cloud_saved_track.inc"
static unsigned export_revision;
static int export_selected(void){
 if(selected!=UINT32_MAX){
  BITMAP_LOCK();
  int rc=saved_track(selected,export_revision);
  BITMAP_UNLOCK();
  TRY(rc);
  return make_note();
 }
 if(editing||layer_status!=1||view_page!=export_revision||blank_layer(layer_bits,LAYER_RAW))return -ENODATA;
 work=db;
 if(work.n>=DOCS)return -ENOSPC;
 char id[37];TRY(make_uuid(id));TRY(set_clock());
 struct doc *d=work.docs+work.n++;
 memset(d,0,sizeof(*d));strcpy(d->id,id);
 snprintf(d->title,sizeof(d->title),"PDF ink p%u %.8s",view_page+1,id);
 int n=snprintf((char*)buf,MAX_INDEX,"{\"fileType\":\"pdf\",\"pageCount\":1,\"lastOpenedPage\":0,\"orientation\":\"portrait\"}");
 TRY(note_part(0,id,".content",n));
 n=snprintf((char*)buf,MAX_INDEX,"{\"type\":\"DocumentType\",\"visibleName\":\"%s\",\"parent\":\"\",\"lastModified\":\"%lld\",\"version\":1,\"pinned\":false,\"deleted\":false}",d->title,(long long)time(NULL)*1000);
 TRY(note_part(1,id,".metadata",n));
 buf[0]='\n';TRY(note_part(2,id,".pagedata",1));
 n=ink_pdf();TRY(n);TRY(note_part(3,id,".pdf",n));
 TRY(tree(files,4,d->local));
 n=encode_index((char*)buf,MAX_INDEX,false,files,4,3);
 TRY(n);TRY(object_write(d->local,n));return save_library();
}

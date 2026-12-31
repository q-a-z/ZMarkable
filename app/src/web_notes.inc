// Display and browser have independent rasters. Share only the immutable
// page ordering logic while the worker holds the catalog lease.
static uint8_t web_raster[1620*1976];
static size_t web_total,web_fill;
static int web_length(const uint8_t *p,size_t n){web_total+=n;return 0;}
static int web_emit(const uint8_t *p,size_t n){
 if(web_fill+n>sizeof scratch){TRY(web_write(scratch,web_fill));web_fill=0;}
 memcpy(scratch+web_fill,p,n);web_fill+=n;return 0;
}
static int web_pixels(unsigned w,unsigned h){
 web_total=web_fill=0;
 TRY(pack_shot(web_raster,w*h,web_length));
 if(web_header(200,"application/octet-stream",web_total)||
    pack_shot(web_raster,w*h,web_emit)||web_write(scratch,web_fill))return -ECANCELED;
 return 0;
}
static int web_raw(const uint8_t *data,unsigned len){
 return web_header(200,"application/octet-stream",len)||web_write(data,len)?-ECANCELED:0;
}
#ifdef FERRARI_PDF_INK
extern int web_local_row(unsigned,unsigned*,unsigned*,char*,unsigned*);
extern int web_local_read(unsigned,unsigned,uint8_t*,bool);
static int web_local_list(void){
 unsigned seq=0,len,paper;
 int pos=1;buf[0]='[';
 for(unsigned i=0;i<31;i++){
  char name[46]={0};
  int type=web_local_row(i,&seq,&len,name,&paper);
  TRY(type);
  if(!type)continue;
  pos+=snprintf((char*)buf+pos,MAX_INDEX-pos,"%s{\"id\":%u,\"seq\":%u,\"kind\":2,\"local\":%d,\"paper\":%u,\"size\":%u,\"name\":\"",pos==1?"":",",i,seq,type,paper,len);
  if(!name[0])snprintf(name,sizeof name,"%s %u",type==1?"Note":"Draft",i+1);
  for(unsigned j=0;name[j];j++){
   if(name[j]=='"'||name[j]=='\\')buf[pos++]='\\';
   buf[pos++]=(uint8_t)name[j]<32?' ':name[j];
  }
  buf[pos++]='"';buf[pos++]='}';
 }
 strcpy((char*)buf+pos,"]");web_reply(200,(char*)buf);return 0;
}
#endif
static int web_notebook(struct web_request *r,int mode){
 if(r->id>=db.n||kinds[r->id]!=2||db.docs[r->id].hidden)return -EINVAL;
 work=db;
 struct doc *d=work.docs+r->id;
 int fmt,n=document_index(d->local,false,&fmt);
 TRY(n);
 if(mode==0){
  unsigned pages=0;
  for(int j=0;j<n;j++)pages+=ink_entry(files[j].name);
  int pos=snprintf((char*)buf,MAX_INDEX,"{\"pages\":%u,\"parts\":[",pages);
  for(int j=0;j<n;j++){
   const char *name=files[j].name;
   if(strspn(name,"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._/ ")!=strlen(name)||
      *name=='/'||strstr(name,".."))return -ENOTSUP;
   pos+=snprintf((char*)buf+pos,MAX_INDEX-pos,"%s\"%s\"",j?",":"",name);
  }
  strcpy((char*)buf+pos,"]}");web_reply(200,(char*)buf);return 0;
 }
 if(r->dest>=(unsigned)n)return -EINVAL;
 if(mode==1){
  unsigned count=0;
  int i=ink_index(d,n,r->dest,&count);
  TRY(i);
  uint8_t key[32];TRY(unhex(files[i].hash,key));
  struct object *o=lookup(key);
  if(!o)return -ENOENT;
  if(o->len>sizeof web_source)return -EFBIG;
  TRY(cloud_io(o->off,web_source,o->len,false));
  uint8_t check[32];TRY(digest(web_source,o->len,check));
  if(memcmp(check,key,32))return -EBADMSG;
  TRY(rm_preview(web_source,o->len,web_raster,VW,VH));
  return web_pixels(VW,VH);
 }
 uint8_t key[32];TRY(unhex(files[r->dest].hash,key));
 struct object *o=lookup(key);
 if(!o)return -ENOENT;
 TRY(verify_local_object(o->off,o->len,key));
 if(web_header(200,"application/octet-stream",o->len))return -ECANCELED;
 for(unsigned off=0;off<o->len;){
  unsigned len=MIN(32768u,o->len-off);
  if(cloud_io(o->off+off,buf,len,false)||web_write(buf,len))return -ECANCELED;
  off+=len;
 }
 return 0;
}

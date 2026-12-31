// The caller owns busy, the same exclusive lease used by zcloud.
// No client supplied paths are ever passed to the filesystem.
static int web_name(const char *p){
 size_t n=0;
 while(p && *p){
  unsigned char ch=*p++;
  if(ch=='%'){
   if(!p[0]||!p[1])return -EINVAL;
   int hi=hexval(p[0]>='A'&&p[0]<='F'?p[0]+32:p[0]);
   int lo=hexval(p[1]>='A'&&p[1]<='F'?p[1]+32:p[1]);
   if(hi<0||lo<0)return -EINVAL;
   ch=hi*16+lo;p+=2;
  }
  if(ch<32||ch==127||ch=='/'||ch=='\\'||ch=='"'||n>=sizeof(pending.name)-1)return -EINVAL;
  pending.name[n++]=ch;
 }
 pending.name[n]=0;
 return !n||!strcmp(pending.name,".")||!strcmp(pending.name,"..")?-EINVAL:0;
}
static int web_files(void){
 int pos=snprintf((char*)buf,MAX_INDEX,"{\"rev\":%u,\"free\":%u,\"files\":[",db.seq,(unsigned)(END-db.tail));
 for(unsigned i=0;i<db.n;i++){
  const struct doc *d=db.docs+i;
  if(pos+1024>=MAX_INDEX)return -EFBIG;
  pos+=snprintf((char*)buf+pos,MAX_INDEX-pos,"%s{\"id\":%u,\"parent\":%u,\"kind\":%u,\"size\":%u,\"trash\":%u,\"missing\":%u,\"name\":\"",
    i?",":"",i,parents[i],kinds[i],sizes[i],d->hidden,offline_body[i]);
  for(const unsigned char *p=(const unsigned char*)(full_titles[i][0]?full_titles[i]:d->title);*p;p++){
   if(*p=='"'||*p=='\\')buf[pos++]='\\';
   buf[pos++]=*p<32?' ':*p;
  }
  buf[pos++]='"';buf[pos++]='}';
 }
 strcpy((char*)buf+pos,"]}");
 web_reply(200,(char*)buf);
 return 0;
}
static int web_download(unsigned i){
 work=db;
 struct doc *d=work.docs+i;
 int fmt,n=document_index(d->local,false,&fmt);
 TRY(n);
 for(int j=0;j<n;j++){
  if(!book_member(d->id,files[j].name))continue;
  uint8_t key[32];
  TRY(unhex(files[j].hash,key));
  struct object *o=lookup(key);
  if(!o)return -ENOENT;
  if(web_header(200,"application/octet-stream",o->len))return -ECANCELED;
  for(uint32_t pos=0;pos<o->len;){
   size_t chunk=MIN(o->len-pos,32768u);
   if(!web_live()||cloud_io(o->off+pos,buf,chunk,false)||web_write(buf,chunk))return -ECANCELED;
   pos+=chunk;
  }
  return 0;
 }
 return -ENOENT;
}
static int web_receive(struct web_request *r,uint8_t key[32]){
 psa_hash_operation_t hash=PSA_HASH_OPERATION_INIT;
 if(psa_hash_setup(&hash,PSA_ALG_SHA_256))return -EIO;
 int rc=-EIO;
 memcpy(buf,r->body,r->have);
 for(uint32_t pos=0;pos<r->len;){
  size_t chunk=MIN(r->len-pos,32768u);
  size_t got=pos?0:r->have;
  while(got<chunk){
   if(!web_live())goto done;
   int n=zsock_recv(web_fd,buf+got,chunk-got,0);
   if(n<=0)goto done;
   got+=n;
  }
  if(!web_live()||psa_hash_update(&hash,buf,chunk)||cloud_io(work.tail+pos,buf,chunk,true))goto done;
  pos+=chunk;
 }
 size_t n;
 if(!psa_hash_finish(&hash,key,32,&n)&&n==32)rc=0;
done:
 psa_hash_abort(&hash);
 return rc;
}
#include "web_manifest.h"
static int web_manifest(struct doc *d){
 web_sort_parts(files);
 TRY(tree(files,3,d->local));
 int len=encode_index((char*)buf,MAX_INDEX,false,files,3,3);
 TRY(len);
 TRY(object_write(d->local,len));
 int format;
 int n=document_index(d->local,false,&format);
 return n==3?0:-EBADMSG;
}
static int web_import(struct web_request *r){
 static uint8_t proof[320*420];
 static const char *suffix[]={"","","",".pdf",".epub",".fb2",".fb2.zip",".txt",".mobi",".html",".cbz",".djvu"};
 TRY(destination(r->dest,UINT32_MAX));
 TRY(web_name(r->title));
 int kind=0;
 for(char *p=pending.name+1;*p;p++)if(*p=='.'&&(kind=book_suffix(p)))break;
 if(!kind||!r->len)return -ENOTSUP;
 for(unsigned i=0;i<db.n;i++)if(parents[i]==r->dest&&!strcmp(db.docs[i].title,pending.name))return -EEXIST;
 work=db;
 if(work.n>=DOCS||work.used+4>OBJECTS||r->len>END-work.tail||END-work.tail-r->len<2*MAX_INDEX)return -ENOSPC;
 const char *parent=r->dest==UINT32_MAX?"":work.docs[r->dest].id;
 if(strspn(parent,"0123456789abcdefABCDEF-")!=strlen(parent))return -EINVAL;
 uint8_t key[32];
 TRY(web_receive(r,key));
 TRY(verify_local_object(work.tail,r->len,key));
 if(!web_live())return -ECANCELED;
 close_book();opened[0]=0;
 opened_off=work.tail;opened_len=r->len;
 int pages=0;
 int rc=render_book(NULL,read_book,r->len,kind,0,&pages,proof,320,420);
 int detected=reader_kind();
 close_book();
 if(rc||pages<=0||detected!=kind)return -ENOTSUP;
 struct object *o=lookup(key);
 if(!o){
  o=work.obj+work.used++;
  memcpy(o->hash,key,32);o->off=work.tail;o->len=r->len;
  work.tail+=r->len;
 }else if(o->len!=r->len)return -EBADMSG;
 struct doc *d=work.docs+work.n++;
 memset(d,0,sizeof *d);
 TRY(make_uuid(d->id));
 d->id[14]='8';
 strcpy(d->title,pending.name);
 TRY(set_clock());
 int len=snprintf((char*)buf,MAX_INDEX,"{\"fileType\":\"%s\",\"pageCount\":%d}",suffix[kind]+1,pages);
 TRY(note_part(0,d->id,".content",len));
 len=snprintf((char*)buf,MAX_INDEX,"{\"type\":\"DocumentType\",\"visibleName\":\"%s\",\"parent\":\"%s\",\"pinned\":false,\"deleted\":false,\"version\":1,\"lastModified\":\"%lld\"}",d->title,parent,(long long)time(NULL)*1000);
 TRY(note_part(1,d->id,".metadata",len));
 memset(files+2,0,sizeof files[2]);
 snprintf(files[2].name,sizeof files[2].name,"%s%s",d->id,suffix[kind]);
 hexstr(key,files[2].hash);files[2].size=r->len;
 TRY(web_manifest(d));
 if(!web_live())return -ECANCELED;
 return save_library();
}
static uint8_t web_source[3*1024*1024];
#include "web_notes.inc"
static int web_library(struct web_request *r){
#ifdef FERRARI_PDF_INK
 if(!strcmp(r->route,"GET /api/local HTTP/1.1"))return web_local_list();
 if(!strcmp(r->route,"GET /api/local-page HTTP/1.1")||!strcmp(r->route,"GET /api/local-source HTTP/1.1")){
  bool raw=strstr(r->route,"source")!=NULL;
  int len=web_local_read(r->id,r->seq,web_raster,raw);
  TRY(len);
  return raw?web_raw(web_raster,len):web_pixels(1620,1976);
 }
#endif
 if(!strcmp(r->route,"GET /api/files HTTP/1.1"))return web_files();
 if(r->seq!=db.seq)return -ESTALE;
 if(!strcmp(r->route,"GET /api/notebook HTTP/1.1"))return web_notebook(r,0);
 if(!strcmp(r->route,"GET /api/page HTTP/1.1"))return web_notebook(r,1);
 if(!strcmp(r->route,"GET /api/part HTTP/1.1"))return web_notebook(r,2);
 if(!strcmp(r->route,"GET /api/download HTTP/1.1"))return r->id<db.n?web_download(r->id):-EINVAL;
 if(editing||!web_live())return -EBUSY;
 if(!strcmp(r->route,"PUT /api/book HTTP/1.1")){
  TRY(web_import(r));
 }else{
  static const char *routes[]={"POST /api/folder HTTP/1.1","POST /api/rename HTTP/1.1","POST /api/move HTTP/1.1","POST /api/copy HTTP/1.1","POST /api/trash HTTP/1.1","POST /api/restore HTTP/1.1"};
  int action=0;
  for(unsigned i=0;i<ARRAY_SIZE(routes);i++)if(!strcmp(r->route,routes[i]))action=NEW_FOLDER+i;
  if(!action||(action!=NEW_FOLDER&&r->id>=db.n))return -EINVAL;
  if(action==NEW_FOLDER||action==RENAME||action==COPY_FILE){TRY(web_name(r->title));}
  if(action==HIDE)for(unsigned j=0;j<db.n;j++)if(parents[j]==r->id)return -ENOTEMPTY;
  pending.dest=r->dest;
  work=db;
  TRY(stage_file_origin(r->id,action,true));
  if(!web_live())return -ECANCELED;
  TRY(save_library());
 }
 index_error=catalog();
 atomic_inc(&revision);
 web_reply(200,index_error?"Saved. Refresh needed.":"Saved");
 return 0;
}

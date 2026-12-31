// Probe the seekable source before handing it to a decoder. Never extract
// archives to a path or let a text fallback swallow an unknown binary.
#include "book_format.h"
extern fz_document_handler fb2_document_handler, txt_document_handler, mobi_document_handler;
extern fz_document_handler html_document_handler, cbz_document_handler;
extern int djvu_page(const unsigned char *,book_reader,size_t,int,int *,unsigned char *,int,int);
static int active_kind;
int reader_kind(void){return active_kind;}
static int signature(const unsigned char *p,size_t n,int hint)
{
 if(n>=8&&!memcmp(p,"AT&TFORM",8))return BOOK_DJVU;
 if(n>=4&&!memcmp(p,"PK\003\004",4))return BOOK_EPUB; // inspect directory next
 if(n>=68&&!memcmp(p+60,"BOOKMOBI",8))return BOOK_MOBI;
 for(size_t i=0;i+5<=n && i<1024;i++)if(!memcmp(p+i,"%PDF-",5))return BOOK_PDF;
 if(hint==BOOK_TXT && n>=2 && ((p[0]==0xff&&p[1]==0xfe)||(p[0]==0xfe&&p[1]==0xff)))return BOOK_TXT;
 if(memchr(p,0,n))return 0;
 if(strstr((const char*)p,"<FictionBook"))return BOOK_FB2;
 for(size_t i=0;i+5<=n;i++)if(p[i]=='<'&&(!fz_strncasecmp((const char*)p+i,"<html",5)||
  !fz_strncasecmp((const char*)p+i,"<body",5)||!fz_strncasecmp((const char*)p+i,"<!doctype html",14)))return BOOK_HTML;
 return hint==BOOK_TXT||hint==BOOK_HTML?hint:0;
}
static int zip_kind(fz_archive *zip,const char **fb)
{
 if(fz_has_archive_entry(ctx,zip,"META-INF/container.xml"))return BOOK_EPUB;
 int images=0;
 for(int i=0;i<fz_count_archive_entries(ctx,zip);i++){
  const char *s=fz_list_archive_entry(ctx,zip,i);
  if(!s||!strncmp(s,"__MACOSX/",9))continue;
  const char *ext=strrchr(s,'.');
  if(!ext)continue;
  if(!fz_strcasecmp(ext,".fb2")){
   if(*fb)return 0;
   *fb=s;
  }
  if(!fz_strcasecmp(ext,".png")||!fz_strcasecmp(ext,".jpg")||
     !fz_strcasecmp(ext,".jpeg")||!fz_strcasecmp(ext,".webp"))images++;
 }
 return *fb?BOOK_FB2_ZIP:images?BOOK_CBZ:0;
}
static fz_document *open_format(fz_stream *in,int kind)
{
 fz_archive *zip=NULL;
 fz_stream *entry=NULL,*decoded=NULL;
 fz_buffer *body=NULL;
 fz_document *result=NULL;
 fz_var(zip);fz_var(entry);fz_var(decoded);fz_var(body);fz_var(result);
 fz_try(ctx){
  if(kind==BOOK_EPUB){
   const char *fb=NULL;
   zip=fz_open_zip_archive_with_stream(ctx,in);
   kind=zip_kind(zip,&fb);
   if(kind==BOOK_FB2_ZIP){
    entry=fz_open_archive_entry(ctx,zip,fb);
    body=fz_read_best(ctx,entry,4096,NULL,32u<<20);
    fz_terminate_buffer(ctx,body);
    if(signature(body->data,body->len,0)!=BOOK_FB2)fz_throw(ctx,FZ_ERROR_FORMAT,"missing FictionBook root");
    decoded=fz_open_buffer(ctx,body);
   }
   fz_seek(ctx,in,0,SEEK_SET);
  }
  fz_document_handler *handler;
  const char *name;
  switch(kind){
   case BOOK_PDF: handler=&pdf_document_handler;name="book.pdf";break;
   case BOOK_EPUB: handler=&epub_document_handler;name="book.epub";break;
   case BOOK_FB2: case BOOK_FB2_ZIP:handler=&fb2_document_handler;name="book.fb2";break;
   case BOOK_TXT:handler=&txt_document_handler;name="book.txt";break;
   case BOOK_MOBI:handler=&mobi_document_handler;name="book.mobi";break;
   case BOOK_HTML:handler=&html_document_handler;name="book.html";break;
   case BOOK_CBZ:handler=&cbz_document_handler;name="book.cbz";break;
   default:fz_throw(ctx,FZ_ERROR_FORMAT,"unsupported book");
  }
  fz_register_document_handler(ctx,handler);
  result=fz_open_document_with_stream(ctx,name,decoded?decoded:in);
  active_kind=kind;
 }
 fz_always(ctx){
  fz_drop_stream(ctx,decoded);fz_drop_buffer(ctx,body);
  fz_drop_stream(ctx,entry);fz_drop_archive(ctx,zip);
 }
 fz_catch(ctx){fz_rethrow(ctx);}
 return result;
}

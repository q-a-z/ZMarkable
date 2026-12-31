// Synchronous bundled DjVu adapter. No file names from the book reach the OS.
// DjVuLibre decodes BZZ, JB2, IW44 and foreground palettes.
#include "BSByteStream.h"
#include "JB2Image.h"
#include "IW44Image.h"
#include "GPixmap.h"
#include "GBitmap.h"
#include "DjVuPalette.h"
#include <new>
using namespace DJVU;
extern "C" unsigned char reader_pixel(int,int,const unsigned char *);
namespace {
using Reader=int (*)(size_t,unsigned char *,size_t);
struct Input {
 const unsigned char *mem;
 Reader read;
 size_t size;
 void copy(size_t pos,void *dst,size_t n) const {
  if(pos>size || n>size-pos) throw -EBADMSG;
  if(read){int rc=read(pos,(unsigned char*)dst,n); if(rc)throw rc;}
  else memcpy(dst,mem+pos,n);
 }
};
struct Range:ByteStream {
 Input src;
 size_t start,len,at=0;
 unsigned char cache[8192];
 size_t base=0,used=0;
 Range(Input s,size_t a,size_t n):src(s),start(a),len(n){}
 long tell() const override{return at;}
 size_t read(void *ptr,size_t n) override {
  if(n>len-at)n=len-at;
  if(!src.read || n>=sizeof(cache))src.copy(start+at,ptr,n);
  else {
   if(at<base||at+n>base+used){
    base=at;used=len-at<sizeof(cache)?len-at:sizeof(cache);
    src.copy(start+at,cache,used);
   }
   memcpy(ptr,cache+at-base,n);
  }
  at+=n;return n;
 }
};
unsigned be(const unsigned char *p){return unsigned(p[0])<<24|p[1]<<16|p[2]<<8|p[3];}
struct Chunk {
 Input src;
 size_t start,end;
 char tag[5]={};
 Chunk(Input s,size_t at,size_t limit):src(s){
  unsigned char h[8];
  if(at>limit||limit-at<8)throw -EBADMSG;
  s.copy(at,h,8);memcpy(tag,h,4);
  start=at+8;
  if(be(h+4)>limit-start)throw -EBADMSG;
  end=start+be(h+4);
 }
 bool is(const char *id)const{return !memcmp(tag,id,4);}
 bool form(const char *id)const{
  char v[4];if(!is("FORM")||end-start<4)return false;
  src.copy(start,v,4);return !memcmp(v,id,4);
 }
 GP<ByteStream> stream()const{return new Range(src,start,end-start);}
};
template<class F> void children(const Chunk &c,F f){
 for(size_t a=c.start+4;a<c.end;){
  Chunk sub(c.src,a,c.end);f(sub);a=sub.end+(sub.end&1);
 }
}
struct Directory {
 Input src;
 Chunk dir;
 int files;
 size_t limit;
 Directory(Input s,const Chunk &c):src(s),dir(s,c.start+4,c.end),limit(c.end){
  if(!dir.is("DIRM")||dir.end-dir.start<3)throw -EBADMSG;
  unsigned char h[3];s.copy(dir.start,h,3);
  if(h[0]!=0x81)throw -ENOTSUP;
  files=h[1]*256+h[2];
  if(!files || 3+4u*files>=dir.end-dir.start)throw -EBADMSG;
 }
 Chunk entry(int i)const{
  unsigned char v[4];src.copy(dir.start+3+i*4,v,4);
  if(be(v)<dir.end)throw -EBADMSG;
  return Chunk(src,be(v),limit);
 }
 GP<ByteStream> flags_stream()const{
  size_t pos=dir.start+3+4*files;
  GP<ByteStream> bs=BSByteStream::create(new Range(src,pos,dir.end-pos));
  for(int i=0;i<files;i++)bs->read24();
  return bs;
 }
 Chunk page(int p,int &count)const{
  int chosen=-1;count=0;
  // Read the BZZ directory sequentially instead of seeking to every page.
  auto flags=flags_stream();
  for(int i=0;i<files;i++){
   if((flags->read8()&63)==1 && count++==p)chosen=i;
  }
  if(chosen<0)throw -ERANGE;
  Chunk c=entry(chosen);
  if(!c.form("DJVU"))throw -EBADMSG;
  return c;
 }
 Chunk named(const char *name)const{
  auto bs=flags_stream();
  unsigned char *flags=nullptr;
  GPBuffer<unsigned char> store(flags,files);
  if(bs->readall(flags,files)!=(size_t)files)throw -EBADMSG;
  for(int i=0;i<files;i++){
   int fields=1+!!(flags[i]&128)+!!(flags[i]&64);
   for(int f=0;f<fields;f++){
    char id[1024];int k=0;
    do{if(k>=1024)throw -EBADMSG;id[k]=bs->read8();}while(id[k++]);
    if(!f&&!strcmp(id,name))return entry(i);
   }
  }
  throw -ENOENT;
 }
};
GP<JB2Dict> dictionary(void *arg){return *static_cast<GP<JB2Dict>*>(arg);}
GPixel sample(const GP<GPixmap> &map,unsigned x,unsigned y,unsigned w,unsigned h,GPixel fallback){
 if(!map)return fallback;
 return (*map)[y*map->rows()/h][x*map->columns()/w];
}
void paint(const Chunk &page,const Directory *dir,unsigned char *dst,int width,int height){
 unsigned w=0,h=0;
 GP<JB2Dict> dict;
 GP<JB2Image> lines;
 GP<IW44Image> bg,fg;
 GP<DjVuPalette> pal;
 auto load_dict=[&](const Chunk &c){
  if(c.is("Djbz")){dict=JB2Dict::create();dict->decode(c.stream());}
 };
 children(page,[&](const Chunk &c){
  if(c.is("INFO")){
   if(c.end-c.start<4)throw -EBADMSG;
   auto b=c.stream();w=b->read16();h=b->read16();
   if(!w||!h||w*h>80000000u)throw -EFBIG;
  }else if(c.is("INCL")){
   if(!dir || c.end-c.start>=1024)throw -ENOTSUP;
   char name[1024]={};c.src.copy(c.start,name,c.end-c.start);
   Chunk inc=dir->named(name);
   if(!inc.form("DJVI"))throw -EBADMSG;
   children(inc,load_dict);
  }else if(c.is("Sjbz")){
   lines=JB2Image::create();lines->decode(c.stream(),dictionary,&dict);
  }else if(c.is("BG44")||c.is("FG44")){
   auto &m=c.is("BG44")?bg:fg;
   if(!m)m=IW44Image::create_decode();
   m->decode_chunk(c.stream());
  }else if(c.is("FGbz")){
   pal=DjVuPalette::create();pal->decode(c.stream());
  }else if(c.is("BGjp")||c.is("FGjp")||c.is("Smmr"))throw -ENOTSUP;
  else load_dict(c);
 });
 if(!w||!h||(!bg&&!lines))throw -EBADMSG;
 if(lines && (lines->get_width()!=int(w)||lines->get_height()!=int(h)))throw -EBADMSG;
 GP<GPixmap> back,front;
 if(bg){bg->close_codec();back=bg->get_pixmap();}
 if(fg){fg->close_codec();front=fg->get_pixmap();}
 int dw=width,dh=width*h/w;
 if(dh>height){dh=height;dw=height*w/h;}
 if(!dw||!dh)throw -EBADMSG;
 int left=(width-dw)/2,top=(height-dh)/2;
 memset(dst,0,width*height);
 GPixel white={255,255,255};
 auto put=[&](int x,int y,GPixel rgb){
  unsigned char p[]={rgb.r,rgb.g,rgb.b};
  dst[(top+dh-1-y)*width+left+x]=reader_pixel(x,y,p);
 };
 if(back)for(int y=0;y<dh;y++)for(int x=0;x<dw;x++)put(x,y,sample(back,x,y,dw,dh,white));
 if(!lines)return;
 if(pal && pal->colordata.size()!=lines->get_blit_count())throw -EBADMSG;
 for(int i=0;i<lines->get_blit_count();i++){
  auto b=lines->get_blit(i);
  GP<GBitmap> bm=lines->get_shape(b->shapeno).bits;
  if(!bm)continue;
  GPixel color={0,0,0};if(pal)pal->get_color(i,color);
  for(unsigned j=0;j<bm->rows() && j+b->bottom<h;j++){
   const unsigned char *row=(*bm)[j];
   for(unsigned k=0;k<bm->columns() && k+b->left<w;k++)if(row[k]){
    unsigned sx=k+b->left,sy=j+b->bottom;
    for(unsigned y=sy*dh/h;y<((sy+1)*dh+h-1)/h;y++)
     for(unsigned x=sx*dw/w;x<((sx+1)*dw+w-1)/w;x++)
      put(x,y,sample(front,sx,sy,w,h,color));
   }
  }
 }
}
}
extern "C" int djvu_page(const unsigned char *data,Reader read,size_t length,int page,int *count,unsigned char *pixels,int w,int h){
 try{
  Input input{data,read,length};
  Chunk root(input,4,length);
  if(root.form("DJVU")){
   *count=1;if(page)return -ERANGE;paint(root,nullptr,pixels,w,h);
  }else if(root.form("DJVM")){
   Directory d(input,root);paint(d.page(page,*count),&d,pixels,w,h);
  }else return -ENOTSUP;
  return 0;
 }catch(int rc){return rc;}catch(const std::bad_alloc &){return -ENOMEM;}catch(...){return -EBADMSG;}
}

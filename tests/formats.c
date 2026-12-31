#include <stdio.h>
#include <errno.h>
#include <stdlib.h>
#include <assert.h>
#include <string.h>
#include "formats.h"
extern int render_book(const unsigned char *,int (*)(size_t,unsigned char *,size_t),size_t,int,int,int*,unsigned char*,int,int);
extern int reader_kind(void);
extern void close_book(void);
static unsigned char pixels[1440*1800],first[sizeof(pixels)];
static unsigned idx;
static int fetch(size_t off,unsigned char *p,size_t n){
 assert(off<=samples[idx].size && n<=samples[idx].size-off);
 memcpy(p,samples[idx].data+off,n);return 0;
}
static void invalid_inputs(void){
 int count=0;
 const unsigned char unknown[]={1,0,2,3};
 assert(render_book(unknown,NULL,sizeof(unknown),7,0,&count,pixels,1440,1800)==-ENOTSUP);
 assert(render_book(sample11,NULL,sizeof(sample11)-5,11,0,&count,pixels,1440,1800)==-EBADMSG);
 unsigned char locked[sizeof(sample8)];
 memcpy(locked,sample8,sizeof(sample8));
 locked[locked[81]+13]=1;
 assert(render_book(locked,NULL,sizeof(locked),8,0,&count,pixels,1440,1800)==-EACCES);
 close_book();
}
int main(void){
 invalid_inputs();
 for(idx=0;idx<7;idx++)for(int stream=0;stream<2;stream++){
  int count=0;
  for(int j=0;j<3;j++){
   int rc=render_book(stream?NULL:samples[idx].data,stream?fetch:NULL,samples[idx].size,idx==2?7:3,j==1,&count,pixels,1440,1800);
   unsigned ink=0;
   for(size_t k=0;k<sizeof(pixels);k++)ink+=pixels[k]!=0;
   printf("kind=%u stream=%d page=%d rc=%d got=%d pages=%d ink=%u\n",idx+5,stream,1+(j==1),rc,reader_kind(),count,ink);fflush(stdout);
   assert(rc==0 && reader_kind()==(int)idx+5 && count>=2 && ink);
   if(!j) memcpy(first,pixels,sizeof(first));
   else assert(!!memcmp(first,pixels,sizeof(first))==(j==1));
  }
  close_book();
 }
}

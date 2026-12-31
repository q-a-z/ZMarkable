#include "../app/src/shot_codec.h"
// Real volume mapping, guard and screenshot log on a sparse fake eMMC.
#include <assert.h>
#include <errno.h>
#include <string.h>
#include <stdio.h>
#define FERRARI_LIBRARY_MAP
#include "../app/src/library_span.h"
#define B_START 8593442u
#define B_COUNT 8388608u
#define FILE_BLOCK 30
#define CLOUD_INODE_BLOCK 5
#define CLOUD_INODE_OFFSET 0
#define CLOUD_MARKER "0123456789012345678901234567890123456789"
#define VOLUME_SIZE LIB_BASE_BYTES
#define LIB_PRIMARY
#define MIN(a,b) ((a)<(b)?(a):(b))
#define ROUND_UP(a,b) (((a)+(b)-1)/(b)*(b))
#define k_mutex_lock(a,b) ((void)0)
#define k_mutex_unlock(a) ((void)0)
#define PLAIN 1536u
#define CLOUD_BINDING "0123456789012345"
#define scrub(a,n) memset(a,0,n)
#define wrap_domain(a,b,c,d) (-EIO)
static uint8_t plain[PLAIN],cloud_extent[60]={[2]=1,[17]=16,[20]=100};
static uint32_t cipher[384],block[128],cloud_permit=UINT32_MAX;
#define LE(n) static uint##n##_t sys_get_le##n(const uint8_t *p) {uint##n##_t v;memcpy(&v,p,sizeof v);return v;}
LE(16) LE(32) LE(64)
static int verify_file(void){return 0;}
static int finish(int rc){return rc;}
static int gpt_read(unsigned n){
 memset(block,0,512);
 if(n==1){memcpy(block,"EFI PART",8);block[18]=2;block[20]=128;block[21]=128;}
 else {assert(n==2);block[72]=B_START;block[74]=B_START+B_COUNT-1;}
 return 0;
}
static uint8_t photos[SHOT_BYTES],data[4][512],pixels[SHOT_PIXELS];
static bool stale,fail_header;
static unsigned writes;
static int sector(uint32_t sec,uint32_t *p,bool write){
 assert(p==block);
 if(write){assert(sec==cloud_permit);writes++;}
 if(sec>=SHOT_FIRST && sec<SHOT_FIRST+SHOT_BYTES/512){
  uint8_t *ptr=photos+(sec-SHOT_FIRST)*512;
  if(write && fail_header && sec==SHOT_FIRST)return -EIO;
  if(write)memcpy(ptr,p,512);else memcpy(p,ptr,512);
  return 0;
 }
 const unsigned addr[]={800+32768-1,LIB_DATA,LIB_DATA+((1u<<31)-LIB_BASE_BYTES)/512,LIB_LIMIT-1};
 for(unsigned i=0;i<4;i++)if(sec==addr[i]){
  if(write)memcpy(data[i],p,512);else memcpy(p,data[i],512);
  return 0;
 }
 assert(!write);
 memset(p,0,512);
 switch(sec){
 case 40:p[0]=0x8000;p[1]=VOLUME_SIZE;p[6]=65536;p[8]=0x80000;memcpy(p+10,cloud_extent,60);break;
 case 800:case 808:memcpy(p,CLOUD_MARKER,40);break;
 case 2:p[1]=142889;p[6]=2;break;
 case LIB_FIRST:memcpy(p,LIB_HEAD,40);break;
 case LIB_LAST:if(!stale)memcpy(p,LIB_FOOT,40);break;
 default:assert(0);
 }
 return 0;
}
static uint32_t crc32_ieee(const uint8_t *p,size_t n){
 uint32_t v=~0u;
 while(n--){v^=*p++;for(int i=0;i<8;i++) v=(v>>1)^((v&1)?0xedb88320u:0);}
 return ~v;
}
#include "../app/src/library_guard.inc"
#include "../app/src/cloud_volume.inc"
#include "../app/src/screenshots.inc"
int main(void){
 uint8_t input[]={7,8,9},out[3];
 stale=true;
 assert(cloud_io(LIB_BASE_BYTES-1,input,3,true)==-ESTALE);
 assert(ferrari_screenshot(pixels,0)==-ESTALE && !writes);
 stale=false;
 assert(cloud_io(LIB_BYTES-1,input,2,true)==-ERANGE);
 assert(cloud_io(UINT32_MAX,input,2,true)==-ERANGE && !writes);
 assert(!cloud_io(LIB_BASE_BYTES-1,input,3,true));
 assert(!cloud_io(LIB_BASE_BYTES-1,out,3,false) && !memcmp(input,out,3));
 assert(data[0][511]==7 && data[1][0]==8);
 assert(!cloud_io(1u<<31,input,3,true) && data[2][2]==9);
 assert(!cloud_io(LIB_BYTES-1,input,1,true) && data[3][511]==7);
 assert(shot_sector(SHOT_BYTES,true)==-ERANGE);
 fail_header=true;
 for(unsigned i=0;i<120000;i++) pixels[i]=i%247;
 assert(ferrari_screenshot(pixels,1)==-EIO);
 fail_header=false;
 memset(pixels,0,sizeof pixels);
 for(unsigned i=0;i<300;i++)pixels[i]=i%247;
 assert(ferrari_screenshot(pixels,0)==1);
 assert(ferrari_screenshot(pixels,3)==2);
 struct shot_header h;
 unsigned off;
 assert(!shot_find(2,&h,&off) && h.flags==3 && off>512);
 FILE *f=fopen("build/desk/test-shot.bin","wb");
 assert(f && fwrite(photos+off+512,1,h.size,f)==h.size);
 fclose(f);
 photos[8]^=1;
 assert(shot_find(2,&h,&off)==-EBADMSG);
 return 0;
}

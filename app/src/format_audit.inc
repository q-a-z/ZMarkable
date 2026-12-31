// Test books are linked only into an explicit, read-only diagnostic FIT.
// Run on the same worker, using the normal memory and stream paths.
#include "formats.h"
extern void audit_record_pixels(unsigned,unsigned,unsigned,int,unsigned,const uint8_t *,size_t);
static unsigned sample_index;
static int sample_read(size_t off,uint8_t *dst,size_t len)
{
 size_t size=samples[sample_index].size;
 if(off>size || len>size-off)return -ERANGE;
 memcpy(dst,samples[sample_index].data+off,len);
 return 0;
}
static void check_formats(void)
{
 for(sample_index=0;sample_index<ARRAY_SIZE(samples);sample_index++){
  for(unsigned stream=0;stream<2;stream++){
   close_book();
   for(unsigned step=0;step<3;step++){
    int pages=0;
    uint32_t start=k_uptime_get_32();
    int rc=render_book(stream?NULL:samples[sample_index].data,stream?sample_read:NULL,
       samples[sample_index].size,sample_index==2?BOOK_TXT:BOOK_PDF,step==1,
       &pages,view_pixels,VW,VH);
    unsigned ms=k_uptime_get_32()-start;
    audit_record_pixels(stream*10+sample_index,rc?0:reader_kind(),step+1,rc?rc:pages,
                        ms,rc?NULL:view_pixels,sizeof(view_pixels));
    if(rc)break;
   }
   close_book();
  }
 }
}

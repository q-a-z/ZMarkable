// Display publishes one immutable sample per request. Never hold a display
// lock while encoding or sending. A command belongs to one frame and epoch.
#include "shot_codec.h"
#include <zephyr/sys/crc.h>
static K_MUTEX_DEFINE(mirror_lock);
static atomic_t mirror_want;
static uint8_t sample_frame[810*1080], packet[810*1080+16384];
static unsigned packet_len,frame_id,frame_hash;
static int frame_epoch,command_epoch,cmd[4];
static int64_t frame_time,command_time;
static bool frame_private;
static atomic_t watching_until;
int mirror_watching(void){
 return atomic_get(&web_epoch)&&k_uptime_get()<atomic_get(&watching_until);
}
static uint8_t sample_pixel(const uint8_t *p){
 return MAX(MAX(p[0],p[1]),MAX(p[1620],p[1621]));
}
static bool still_visible(const uint8_t *src){
 for(int y=0;y<1080;y++)for(int x=0;x<810;x++){
  if(sample_frame[y*810+x]!=sample_pixel(src+y*3240+x*2))return false;
 }
 return true;
}
static int mirror_emit(const uint8_t *p,size_t n){
 if(n>sizeof(packet)-packet_len)return -ENOSPC;
 memcpy(packet+packet_len,p,n);packet_len+=n;return 0;
}
int mirror_pending(void){
 return atomic_get(&web_epoch)&&atomic_get(&mirror_want);
}
int mirror_poll(const uint8_t *src,int blocked,int *out){
 int session=atomic_get(&web_epoch);
 if(!session||!atomic_get(&mirror_want)||k_mutex_lock(&mirror_lock,K_NO_WAIT))return 0;
 int have=0;
 if(command_epoch){
  if(!blocked&&command_epoch==session&&k_uptime_get()-command_time<1500&&still_visible(src)){
   memcpy(out,cmd,sizeof cmd);have=1;
  }
  command_epoch=0;
 }
 if(!have){
  frame_private=blocked;
  if(!blocked){
   for(int y=0;y<1080;y++)for(int x=0;x<810;x++){
    const uint8_t *p=src+y*3240+x*2;
    sample_frame[y*810+x]=sample_pixel(p);
   }
  }
  frame_epoch=session;
  frame_time=k_uptime_get();
 }
 atomic_clear(&mirror_want);
 k_mutex_unlock(&mirror_lock);
 return have;
}
static int mirror_route(struct web_request *r){
 if(!strcmp(r->route,"POST /api/touch HTTP/1.1")){
  unsigned xy[4];char *s=r->title;
  for(int i=0;i<4;i++){
   if(!s)return web_reply(400,"Missing coordinates");
   char *next=strchr(s,',');
   if(next)*next++=0;
   if(web_number(s,xy+i)||xy[i]>=(i%2?2160:1620))return web_reply(400,"Invalid point");
   s=next;
  }
  k_mutex_lock(&mirror_lock,K_FOREVER);
  bool ok=web_live()&&frame_epoch==web_gen&&!frame_private&&r->seq==frame_id&&
    k_uptime_get()-frame_time<3500&&!command_epoch;
  if(ok){
   memcpy(cmd,xy,sizeof cmd);command_epoch=web_gen;command_time=k_uptime_get();
   frame_epoch=0;atomic_set(&mirror_want,1);
  }
  k_mutex_unlock(&mirror_lock);
  return web_reply(ok?200:409,ok?"Queued":"Wait for a current frame");
 }
 int64_t start=k_uptime_get();
 atomic_set(&watching_until,start+3000);
 for(;;){
  if(!web_live())return -ECANCELED;
  k_mutex_lock(&mirror_lock,K_FOREVER);
  if(command_epoch&&(command_epoch!=web_gen||k_uptime_get()-command_time>=1500))command_epoch=0;
  if(!command_epoch&&frame_epoch==web_gen&&frame_time>=start)break;
  atomic_set(&mirror_want,1);
  k_mutex_unlock(&mirror_lock);
  if(k_uptime_get()-start>2400)return web_reply(503,"Display busy");
  k_msleep(25);
 }
 if(!web_live()){k_mutex_unlock(&mirror_lock);return -ECANCELED;}
 if(frame_private){k_mutex_unlock(&mirror_lock);return web_reply(403,"Close quick settings or private input on the tablet");}
 unsigned hash=crc32_ieee(sample_frame,sizeof sample_frame);
 if(!frame_id||hash!=frame_hash){frame_hash=hash;++frame_id;}
 packet_len=4;memcpy(packet,&frame_id,4);
 int rc=r->seq==frame_id?0:pack_shot(sample_frame,sizeof sample_frame,mirror_emit);
 k_mutex_unlock(&mirror_lock);
 if(rc)return web_reply(500,"Frame too large");
 TRY(web_header(200,"application/octet-stream",packet_len));
 return web_write(packet,packet_len);
}

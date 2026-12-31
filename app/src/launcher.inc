// The default OS lives in the sealed preferences (options[8], high nibble).
// Sector 7 is reserved for a public, single-use return ticket. Never persist
// a boot command, credentials, or an executable path in that sector.
#include <zephyr/random/random.h>
static atomic_t launcher_default;
int launcher_policy(void) { return atomic_get(&launcher_default); }
static void launcher_publish(void)
{
 atomic_set(&launcher_default, (prefs_value(8,0) >> 4) == 1 ? 2 : 1);
}
static int launcher_ticket(bool issue)
{
 int rc=verify_file();
 if(rc)return finish(rc);
 const uint32_t offset=FILE_BLOCK*8+7;
 rc=sector(offset,block,false);
 if(rc)return finish(rc);
 uint8_t expected[512]={0};
 if(memcmp(block,expected,512)){
  if(!memcmp(block,"ZMI1-B",6)){
   memcpy(expected,"ZMI1-B",6);
   if(memcmp(block,expected,512) || issue)return finish(-EBADMSG);
   if(!config.sequence){
    // Retain the seed until the authenticated bank has been read back.
    extern void rust_first_boot_b(uint8_t *);
    rust_first_boot_b(config.options);
    config.valid=1;
    return finish(0);
   }
   memset(expected,0,sizeof(expected));
  }else if(memcmp(block,"ZMB1-",5))return finish(-EBADMSG);
 }else if(!issue)return finish(0);
 if(issue){
  uint8_t id[16];
  if(sys_csrand_get(id,sizeof(id)))return finish(-EIO);
  memcpy(expected,"ZMB1-",5);
  for(unsigned i=0;i<16;i++){
   expected[5+i*2]="0123456789abcdef"[id[i]>>4];
   expected[6+i*2]="0123456789abcdef"[id[i]&15];
  }
 }
 memcpy(block,expected,512);
 rc=sector(offset,block,true);
 if(!rc)rc=sector(offset,block,false);
 if(!rc && memcmp(block,expected,512))rc=-EIO;
 return finish(rc);
}
// Called by the display owner after the draft flush. Fence background I/O
// until reset, but release all locks if the switch cannot be completed.
int launcher_switch(void)
{
#ifdef FERRARI_CLOUD
 extern bool launcher_reserve(bool);
 if(!launcher_reserve(true))return -EBUSY;
#endif
 k_mutex_lock(&disk_lock,K_FOREVER);
 int rc=prefs_state()==1 ? launcher_ticket(launcher_policy()==2) : -EBUSY;
 if(!rc)ferrari_return_to_stock();
 k_mutex_unlock(&disk_lock);
#ifdef FERRARI_CLOUD
 launcher_reserve(false);
#endif
 return rc;
}

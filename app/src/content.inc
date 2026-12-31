// Two-bank resource volume. Its inode is bound once at provisioning.
// Updating either bank in place never changes the firmware or the map.
#include "content_map.h"
static int content_io(unsigned logical,bool write)
{
 for(unsigned i=0;i<sys_get_le16(content_extent+2);i++){
  const uint8_t *e=content_extent+12*i+12;
  unsigned delta=logical/8-sys_get_le32(e);
  if(delta<sys_get_le16(e+4)){
   unsigned base=sys_get_le32(e+8)+delta;
   if(!base||base>=B_COUNT/8)return -ERANGE;
   if (write && (logical<16 || logical>=1296))return -EPERM;
   unsigned at=base*8+logical%8;
   if(write) content_permit=at;
   int rc=sector(at,block,write);
   content_permit=UINT32_MAX;
   return rc;
  }
 }
 return -ESTALE;
}
static int content_open(void)
{
 int rc=verify_file();
 if(rc)return rc;
 rc=sector(CONTENT_INODE_BLOCK*8+CONTENT_INODE_OFFSET/512,block,false);
 if(rc)return rc;
 const uint8_t *p=(uint8_t *)block+CONTENT_INODE_OFFSET%512;
 if((sys_get_le16(p)&0xf03f)!=0x8000 || sys_get_le32(p+4)!=663552 ||
    sys_get_le32(p+108)||sys_get_le16(p+26)!=1||!(sys_get_le32(p+32)&0x80000)||
    memcmp(p+40,content_extent,60))return -ESTALE;
 for(int i=0;i<2;i++){
  rc=content_io(i*8,false);
  if(rc)return rc;
  if(memcmp(block,CONTENT_MARKER,40))return -ESTALE;
 }
 return 0;
}
int content_read(unsigned bank,uint8_t *dst,unsigned bytes)
{
 if(bank>1 || !bytes || bytes>327680)return -EINVAL;
 k_mutex_lock(&disk_lock,K_FOREVER);
 int rc=content_open();
 for(unsigned i=0;!rc && i<bytes;i+=512){
  rc=content_io(16+bank*640+i/512,false);
  if(!rc)memcpy(dst+i,block,MIN(512u,bytes-i));
 }
 rc=finish(rc);
 k_mutex_unlock(&disk_lock);
 return rc;
}
extern uint32_t rust_content_revision(void);

extern uint32_t rust_ui_package(void);

// Invalidate the inactive header before overwriting payload. The last sector
// written is always the publication record. Every changed sector is read back.
static int content_put(unsigned at,const uint8_t *data,unsigned len)
{
 memset(block,0,512);
 if(len) memcpy(block,data,len);
 int rc=content_io(at,true);
 if(!rc)rc=content_io(at,false);
 if(!rc && len && memcmp(block,data,len))rc=-EIO;
 if(!rc && !len && block[0])rc=-EIO;
 return rc;
}
int content_write(unsigned bank,const uint8_t *src,unsigned n,bool head)
{
 if(bank>1 || n<512 || n>327680 || (head && n!=512))return -EINVAL;
 k_mutex_lock(&disk_lock,K_FOREVER);
 int rc=content_open();
 unsigned base=16+bank*640;
 if(!rc && head){
    rc=content_io(base,false);
    if(!rc && (memcmp(block,"ZMS",3) || memcmp((uint8_t*)block+4,src+4,508)))rc=-ESTALE;
 }
 if(!rc && !head)rc=content_put(base,NULL,0);
 for(unsigned i=512;!rc && i<n;i+=512){
    unsigned len=MIN(512u,n-i);
    rc=content_io(base+i/512,false);
    if(!rc && memcmp(block,src+i,len))rc=content_put(base+i/512,src+i,len);
 }
 if(!rc)rc=content_put(base,src,512);
 rc=finish(rc);
 k_mutex_unlock(&disk_lock);
 return rc;
}
#ifdef CONFIG_SHELL_BACKEND_SSH
#include "package_ssh.inc"
#else
unsigned package_receive(const uint8_t **data){return 0;}
void package_result(int rc){}
#endif

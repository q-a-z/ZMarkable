// Authenticated SSH only. One upload lease, bounded writes at exact offsets.
// Hand off immutable bytes to the display thread; it owns the catalog.
#include <zephyr/sys/crc.h>
#include <zephyr/sys/util.h>
#include <zephyr/shell/shell_ssh.h>
#include <stdlib.h>
extern const struct shell_transport_api shell_ssh_transport_api;
static K_MUTEX_DEFINE(upload_lock);
static K_SEM_DEFINE(upload_done,0,1);
static uint8_t upload[65536];
static unsigned received,expected,checksum;
static int64_t expiry;
static const struct shell *owner;
static atomic_t request;
static int outcome;
unsigned package_receive(const uint8_t **data)
{
 if(!atomic_cas(&request,1,2))return 0;
 *data=upload;
 return expected;
}
void package_result(int rc)
{
 outcome=rc;
 atomic_set(&request,0);
 k_sem_give(&upload_done);
}
static int pkg_number(const char *s,unsigned *v)
{
 if(!*s || strlen(s)>8 || strspn(s,"0123456789abcdef")!=strlen(s))return -EINVAL;
 *v=strtoul(s,NULL,16);
 return 0;
}
static int pkg_locked(const struct shell *sh,size_t n,char **v)
{
 int64_t now=k_uptime_get();
 if(owner && now>=expiry)owner=NULL;
 unsigned a,b;
 if(n==4 && !strcmp(v[1],"begin")){
    if(owner && owner!=sh)return -EBUSY;
    if(pkg_number(v[2],&a)||pkg_number(v[3],&b)||a<128||a>sizeof(upload)||a%64)return -EINVAL;
    expected=a; checksum=b; received=0; owner=sh;
 }else if(owner!=sh)return -EPERM;
 else if(n==4 && !strcmp(v[1],"part")){
    size_t len=strlen(v[3]);
    if(pkg_number(v[2],&a)||a!=received||!len||len%2||len/2>expected-received ||
       hex2bin(v[3],len,upload+received,expected-received)!=len/2)return -EINVAL;
    received+=len/2;
 }else if(n==2 && !strcmp(v[1],"commit")){
    owner=NULL;
    if(received!=expected||crc32_ieee(upload,received)!=checksum)return -EBADMSG;
    atomic_set(&request,1);
    if(k_sem_take(&upload_done,K_SECONDS(4))){
       if(atomic_cas(&request,1,0))return -EBUSY;
       k_sem_take(&upload_done,K_FOREVER);
    }
    return outcome;
 }else return -EINVAL;
 expiry=now+30000;
 return 2;
}
static int pkg_cmd(const struct shell *sh,size_t n,char **v)
{
 if(sh->iface->api!=&shell_ssh_transport_api)return -EPERM;
 k_mutex_lock(&upload_lock,K_FOREVER);
 int rc=pkg_locked(sh,n,v);
 shell_print(sh,"ZPKG %d %u %u",rc,received,rust_content_revision());
 k_mutex_unlock(&upload_lock);
 return rc<0?rc:0;
}
SHELL_CMD_ARG_REGISTER(zpkg,NULL,"zpkg begin|part|commit",pkg_cmd,2,2);


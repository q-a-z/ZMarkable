"""Run firmware launcher.inc on a host with one simulated settings sector."""
import subprocess,tempfile,unittest
from pathlib import Path
class BootSeed(unittest.TestCase):
    def test_seed(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work)
            hdr=root/'zephyr/random/random.h'
            hdr.parent.mkdir(parents=True)
            hdr.write_text('')
            src=root/'seed.c'
            src.write_text(r'''
#include <stdint.h>
#include <stdbool.h>
#include <errno.h>
#include <string.h>
#include <assert.h>
typedef int atomic_t;
#define atomic_get(x) (*(x))
#define atomic_set(x,y) (*(x)=(y))
#define FILE_BLOCK 5
#define K_FOREVER 0
#define k_mutex_lock(l,t) ((void)0)
#define k_mutex_unlock(l) ((void)0)
static uint32_t block[128];
static unsigned char disk[512];
static struct {unsigned sequence;uint8_t options[14],valid;} config;
static int writes,reset,seeded;
static int verify_file(void){return 0;}
static int finish(int rc){return rc;}
static int prefs_state(void){return 1;}
static int prefs_value(int i,int fallback){return config.valid ? config.options[i]:fallback;}
static void ferrari_return_to_stock(void){reset++;}
static int sys_csrand_get(void *dst,unsigned n){memset(dst,0xab,n);return 0;}
// Rust's complete packed default record is tested by installer_boot_choice_only_changes_launcher.
void rust_first_boot_b(uint8_t *o){seeded++;o[8]=16;}
static int sector(unsigned off,void *buf,bool write){
 assert(off==47);
 if(write){memcpy(disk,buf,512);writes++;}else memcpy(buf,disk,512);
 return 0;
}
#include "launcher.inc"
int main(void){
 assert(launcher_ticket(false)==0 && !seeded && !writes);
 launcher_publish();assert(launcher_policy()==1);
 memcpy(disk,"ZMI1-B",6);
 assert(!launcher_ticket(false) && seeded==1 && config.valid && !writes);
 assert(!memcmp(disk,"ZMI1-B",6));
 config.sequence=1;
 assert(!launcher_ticket(false) && seeded==1 && writes==1 && !disk[0]);
 launcher_publish();assert(launcher_policy()==2);
 assert(!launcher_switch() && reset==1 && !memcmp(disk,"ZMB1-",5));
 assert(!launcher_ticket(false) && !disk[0]);
 config.options[8]=0;
 memcpy(disk,"ZMI1-B",6);
 assert(!launcher_ticket(false) && seeded==1 && !disk[0] && !config.options[8]);
 memcpy(disk,"foreign",7);
 assert(launcher_ticket(false)==-EBADMSG && !memcmp(disk,"foreign",7));
 return 0;
}
''')
            subprocess.run(['cc','-I',work,'-I','app/src',src,'-o',root/'seed'],check=True)
            subprocess.run([root/'seed'],check=True)
if __name__=='__main__':unittest.main()

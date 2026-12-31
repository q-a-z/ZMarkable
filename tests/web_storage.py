"""Exercise the actual catalog commit and Web error mapping on simulated media."""
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
src = (root / "app/src/web.inc").read_text()
mapping = src[src.index(" if(rc<0&&rc!=-ECANCELED)"):src.index(" clear(raw,sizeof raw);")]
fake = (root / "tests/emmc_wait.c").read_text().split("int main(")[0]
code = fake + r"""
#include "cloud_fixture.h"
#define request(...) (-EIO)
static int response, web_last_storage_rc, web_storage_errors, writes;
#define web_reply(code,msg) (response=(code))
#define atomic_inc(p) (++*(p))
static int io(uint32_t pos, void *data, size_t len, bool write) {
    if(write && ++writes==1) {
        int rc=wait_irq(2);
        if(rc)return rc;
    }
    return cloud_io(pos,data,len,write);
}
#define cloud_io io
#include "../app/src/cloud_store.inc"
static void commit(void) {
    int catalog_rc=0;
    work=db;
    work.docs[0].hidden=1;
    int rc=save_library();
    if (!rc)response=200;
""" + mapping + r"""
}
int main(void) {
    assert(!load_library());
    db.n=1;
    cmd=24; irq=2;
    ready_at=now+350;
    commit();
    assert(response==200 && writes==2 && !web_storage_errors);
    assert(!load_library() && db.seq==1 && db.docs[0].hidden);
    writes=0; ready_at=now+2000;
    commit();
    assert(response==500 && writes==1 && web_last_storage_rc==-ETIMEDOUT);
    assert(!load_library() && db.seq==1);
    writes=0; ready_at=now; irq=0x10000;
    commit();
    assert(response==500 && writes==1 && web_last_storage_rc==-EIO);
    assert(!load_library() && db.seq==1 && web_storage_errors==2);
    puts("commit and Web mapping OK");
}
"""
with tempfile.TemporaryDirectory() as tmp:
    exe = Path(tmp) / "web_storage"
    subprocess.run(["cc", "-Itests", "-Itests/fixtures", "-std=c11", "-O2",
                    "-x", "c", "-", "-o", str(exe)], input=code, text=True,
                   cwd=root, check=True)
    subprocess.run([exe], check=True)
    # Control run with the previous driver loop, same simulated controller.
    legacy = """
static int wait_irq(uint32_t mask) {
    int64_t end = k_uptime_get() + 100;
    do {
        status = sys_read32(host + 0x30);
        if (status & 0x117f0000) return -EIO;
        if (status & mask) {
            sys_write32(mask, host + 0x30);
            return 0;
        }
    } while (k_uptime_get() < end);
    return -ETIMEDOUT;
}
"""
    control = code.replace('#include "../app/src/emmc_wait.inc"', legacy)
    control = control[:control.index('    assert(response==200')] + """
    assert(response==500 && writes==1 && web_last_storage_rc==-ETIMEDOUT);
    puts("previous 100 ms loop reproduced HTTP 500 on simulated 350 ms write");
}
"""
    subprocess.run(["cc", "-Itests", "-Itests/fixtures", "-std=c11", "-O2",
                    "-x", "c", "-", "-o", str(exe)], input=control, text=True,
                   cwd=root, check=True)
    subprocess.run([exe], check=True)

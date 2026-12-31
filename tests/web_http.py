"""Host tests for the actual firmware HTTP parser, not a second implementation."""
import pathlib
import subprocess
import tempfile
import sys

root = pathlib.Path(__file__).resolve().parents[1]
src = (root / "app/src/web.inc").read_text()
lib = (root / "app/src/web_library.inc").read_text()
index = (root / "app/src/cloud_index.h").read_text()
parser = src[src.index("struct web_request{"):src.index("static int web_auth")]
names = lib[lib.index("static int web_name"):lib.index("static int web_files")]
hexval = index[index.index("static int hexval"):index.index("static int unhex")]
harness = r"""
#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <errno.h>
#include <string.h>
#include <strings.h>
#include <assert.h>
#define TRY(x) do {int r_=(x);if(r_<0)return r_;}while(0)
static struct {char name[96];} pending;
"""
checks = r"""
int main(void){
 struct web_request req={0};
 char put[]="PUT /api/book HTTP/1.1\r\nx-name: A%20B.fb2\r\nContent-Length: 8\r\nX-Dest: 4294967295\r\nX-Revision: 21\r\n\r\nA\0B";
 assert(!web_parse(put,sizeof(put)-1,&req));
 assert(req.len==8&&req.have==3&&!memcmp(req.body,"A\0B",3)&&req.dest==UINT32_MAX&&req.seq==21);
 assert(!web_name(req.title)&&!strcmp(pending.name,"A B.fb2"));
 assert(!web_name("%D0%9A%D0%BD%D0%B8%D0%B3%D0%B0.epub")&&!strcmp(pending.name,"Книга.epub"));
 assert(web_name("%00")&&web_name("..")&&web_name("%2Ffoo")&&web_name("%5c")&&web_name("%")&&web_name("%0D"));
 char dup[]="PUT /api/book HTTP/1.1\r\nContent-Length: 4\r\ncontent-length: 8\r\n\r\n";
 char te[]="PUT /api/book HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n";
 char huge[]="PUT /api/book HTTP/1.1\r\nContent-Length: 4294967296\r\n\r\n";
 assert(web_parse(dup,sizeof(dup)-1,&req)&&web_parse(te,sizeof(te)-1,&req)&&web_parse(huge,sizeof(huge)-1,&req));
 assert(web_equal("12345678","12345678",8)&&!web_equal(NULL,"12345678",8)&&!web_equal("12345679","12345678",8));
}
"""
with tempfile.TemporaryDirectory() as tmp:
    exe = pathlib.Path(tmp) / "check"
    subprocess.run(["cc", "-Wall", "-Werror", "-x", "c", "-", "-o", str(exe)],
                   input=harness+parser+hexval+names+checks, text=True, check=True)
    subprocess.run([exe], check=True)
subprocess.run([sys.executable, str(root / "tools/solid-icons.py"), "--check-web"], check=True)
html = (root / "app/web/index.html").read_text()
subprocess.run(["node", "--check"],input=html.split("<script>")[1].split("</script>")[0],
               text=True, check=True)
print("HTTP parser, file names, token comparison and JS syntax OK")

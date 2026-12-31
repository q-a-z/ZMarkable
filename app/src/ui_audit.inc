// Diagnostic FIT only. Single writer, publish immutable frames after compression.
static uint8_t frames_ram[8u << 20];
static struct shot_header frames_meta[32];
static unsigned frames_at[32], frames_used;
static atomic_t frames_ready;
static int audit_emit(const uint8_t *p,size_t n)
{
	if (n > sizeof(frames_ram)-frames_used) return -ENOSPC;
	memcpy(frames_ram+frames_used,p,n);
	frames_used+=n;
	return 0;
}
int audit_frame(const uint8_t *src,unsigned id)
{
	if (!id || id>ARRAY_SIZE(frames_meta) || id!=(unsigned)atomic_get(&frames_ready)+1) return -EINVAL;
	unsigned start=frames_used;
	int rc=pack_shot(src,SHOT_PIXELS,audit_emit);
	if(rc) {frames_used=start;return rc;}
	frames_at[id-1]=start;
	frames_meta[id-1]=(struct shot_header){.id=id,.size=frames_used-start,.crc=crc32_ieee(src,SHOT_PIXELS)};
	atomic_inc(&frames_ready);
	return 0;
}
static int audit_cmd(const struct shell *sh,size_t n,char **v)
{
	if(sh->iface->api!=&shell_ssh_transport_api)return -EPERM;
	unsigned count=atomic_get(&frames_ready),id=0,offset=0;
	if(n==2 && !strcmp(v[1],"list")){
		shell_print(sh,"ZLIST %u 0",count);
		return 0;
	}
	if(n!=4 || strcmp(v[1],"get") || pkg_number(v[2],&id) || !id || id>count ||
	   pkg_number(v[3],&offset) || offset>=frames_meta[id-1].size) return -EINVAL;
	struct shot_header h=frames_meta[id-1];
	unsigned len=MIN(4096u,h.size-offset);
	shell_print(sh,"ZSHOT %u %u %u 0 %08x",id,offset,h.size,h.crc);
	for(unsigned i=0;i<len;i+=64){
		char hex[129];
		bin2hex(frames_ram+frames_at[id-1]+offset+i,MIN(64u,len-i),hex,sizeof(hex));
		shell_print(sh,"ZD %s",hex);
	}
	shell_print(sh,"ZEND %u",len);
	return 0;
}
SHELL_CMD_REGISTER(zaudit,NULL,"Temporary UI review frames",audit_cmd);

// Append-only measurements, no titles or document contents on the console.
struct audit_result { unsigned id,kind,page,ink,crc,ms; int result; };
static struct audit_result audit_rows[512*8+32];
static atomic_t audit_count, audit_done;
void audit_record_pixels(unsigned id,unsigned kind,unsigned page,int result,unsigned ms,const uint8_t *pixels,size_t len)
{
	unsigned n=atomic_get(&audit_count);
	if(kind==99){atomic_set(&audit_done,result);return;}
	if(n>=ARRAY_SIZE(audit_rows)) return;
	struct audit_result r={.id=id,.kind=kind,.page=page,.result=result,.ms=ms};
	if(pixels){
		for(unsigned i=0;i<len;i++) r.ink+=pixels[i]!=0;
		r.crc=crc32_ieee(pixels,len);
	}
	audit_rows[n]=r;
	atomic_inc(&audit_count);
}
void audit_record(unsigned id,unsigned kind,unsigned page,int result,unsigned ms,const uint8_t *pixels)
{
 audit_record_pixels(id,kind,page,result,ms,pixels,SHOT_PIXELS);
}
static int audit_results(const struct shell *s,size_t argc,char **argv)
{
	unsigned start=0;
	if(argc!=2 || pkg_number(argv[1],&start)) return -EINVAL;
	int done=atomic_get(&audit_done);
	unsigned n=atomic_get(&audit_count);
	shell_print(s,"LIB %u %d",n,done);
	for(unsigned i=start;i<n && i-start<16;i++){
		struct audit_result r=audit_rows[i];
		shell_print(s,"ROW %u %u %u %u %d %u %08x %u",i,r.id,r.kind,r.page,r.result,r.ink,r.crc,r.ms);
	}
	return 0;
}
SHELL_CMD_REGISTER(libresults,NULL,"Reader audit metrics by offset",audit_results);

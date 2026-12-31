// Append-only records in a separate B range. The header is published last.
// disk_lock protects the controller and block scratch, not SSH transmission.
#ifdef __ZEPHYR__
#include <zephyr/sys/crc.h>
#endif
#include "shot_codec.h"
// flags: bit 0 landscape, bit 1 neutral Settings / Reading. Legacy records have only bit 0.
struct shot_header {
	uint32_t magic, id, size, crc, flags, check;
};
#define SHOT_MAGIC 0x31534d5au
static int shot_sector(unsigned pos,bool write)
{
	if (pos%512 || pos>=SHOT_BYTES) return -ERANGE;
	unsigned sec=SHOT_FIRST+pos/512;
	if (write) cloud_permit=sec;
	int rc=sector(sec,block,write);
	cloud_permit=UINT32_MAX;
	return rc;
}
static int shot_open(void)
{
	int rc=cloud_open();
	return rc ? rc : library_guard();
}
// id 0 finds the first unused header. Never recycle damaged or full records.
static int shot_find(unsigned id,struct shot_header *h,unsigned *at)
{
	for (unsigned off=0,i=1; off<SHOT_BYTES; i++) {
		int rc=shot_sector(off,false);
		if (rc) return rc;
		memcpy(h,block,sizeof(*h));
		*at=off;
		if (!h->magic) {
			for (unsigned j=0;j<128;j++) if (block[j]) return -EBADMSG;
			h->id=i;
			return id ? -ENOENT : 0;
		}
		if (h->magic!=SHOT_MAGIC || h->id!=i || h->flags>3 || !h->size ||
		    h->size>SHOT_BYTES-off-512 ||
		    crc32_ieee((uint8_t*)h,offsetof(struct shot_header,check))!=h->check)
			return -EBADMSG;
		if (i==id) return 0;
		off+=512+ROUND_UP(h->size,512);
	}
	return -ENOSPC;
}
static unsigned shot_pos,shot_fill;
static int shot_flush(void)
{
	if (!shot_fill) return 0;
	memset((uint8_t*)block+shot_fill,0,512-shot_fill);
	uint32_t check=crc32_ieee((uint8_t*)block,512);
	int rc=shot_sector(shot_pos,true);
	if (!rc) rc=shot_sector(shot_pos,false);
	if (!rc && check!=crc32_ieee((uint8_t*)block,512)) rc=-EIO;
	shot_pos+=512;
	shot_fill=0;
	return rc;
}
static int shot_emit(const uint8_t *p,size_t n)
{
	while (n) {
		if (shot_pos>=SHOT_BYTES) return -ENOSPC;
		size_t take=MIN(512-shot_fill,n);
		memcpy((uint8_t*)block+shot_fill,p,take);
		shot_fill+=take;
		p+=take;
		n-=take;
		if (shot_fill==512) {
			int rc=shot_flush();
			if (rc) return rc;
		}
	}
	return 0;
}
int ferrari_screenshot(const uint8_t *src,unsigned flags)
{
	if (!src || flags>3) return -EINVAL;
	k_mutex_lock(&disk_lock,K_FOREVER);
	struct shot_header h={0};
	unsigned at=0;
	int rc=shot_open();
	if (!rc) rc=shot_find(0,&h,&at);
	if (!rc) {
		shot_pos=at+512;
		shot_fill=0;
		rc=pack_shot(src,SHOT_PIXELS,shot_emit);
		h.size=shot_pos+shot_fill-at-512;
		if (!rc) rc=shot_flush();
	}
	if (!rc) {
		// A shorter retry after interrupted data writes must leave a clean terminator.
		if (shot_pos<SHOT_BYTES) {
			shot_fill=512;
			memset(block,0,512);
			rc=shot_flush();
		}
	}
	if (!rc) {
		h.magic=SHOT_MAGIC;
		h.flags=flags;
		h.crc=crc32_ieee(src,SHOT_PIXELS);
		h.check=crc32_ieee((uint8_t*)&h,offsetof(struct shot_header,check));
		memset(block,0,512);
		memcpy(block,&h,sizeof(h));
		rc=shot_sector(at,true);
		if (!rc) rc=shot_sector(at,false);
		if (!rc && memcmp(block,&h,sizeof(h))) rc=-EIO;
	}
	rc=finish(rc);
	k_mutex_unlock(&disk_lock);
	return rc ? rc : (int)h.id;
}
#ifdef CONFIG_SHELL_BACKEND_SSH
#include <zephyr/shell/shell_ssh.h>
extern const struct shell_transport_api shell_ssh_transport_api;
#ifdef FERRARI_UI_AUDIT
#include "ui_audit.inc"
#endif
static K_MUTEX_DEFINE(shot_export);
static uint8_t shot_data[4096];
static int shot_cmd(const struct shell *sh,size_t n,char **v)
{
	if (sh->iface->api!=&shell_ssh_transport_api) return -EPERM;
	unsigned id=0,offset=0;
	bool reading_only=n==4 && !strcmp(v[1],"get-reading");
	if (n==4 && (reading_only || !strcmp(v[1],"get"))) {
		if (pkg_number(v[2],&id) || !id || pkg_number(v[3],&offset) ||
		    offset%sizeof(shot_data)) return -EINVAL;
	} else if (n!=2 || strcmp(v[1],"list")) return -EINVAL;
	k_mutex_lock(&shot_export,K_FOREVER);
	k_mutex_lock(&disk_lock,K_FOREVER);
	unsigned at=0,len=0;
	struct shot_header h={0};
	int rc=shot_open();
	if (!rc) rc=shot_find(id,&h,&at);
	if (!id && rc==-ENOSPC) { h.id++; rc=0; at=SHOT_BYTES; }
	if (!rc && id) {
		if (reading_only && !(h.flags&2)) rc=-EACCES;
		else if (offset>=h.size) rc=-ERANGE;
		else len=MIN(sizeof(shot_data),h.size-offset);
		for (unsigned i=0;!rc && i<len;i+=512) {
			rc=shot_sector(at+512+offset+i,false);
			if (!rc) memcpy(shot_data+i,block,MIN(512u,len-i));
		}
	}
	rc=finish(rc);
	k_mutex_unlock(&disk_lock);
	if (rc) shell_print(sh,"ZERR %d",rc);
	else if (!id) shell_print(sh,"ZLIST %u %u",h.id-1,SHOT_BYTES-at);
	else {
		shell_print(sh,"ZSHOT %u %u %u %u %08x",id,offset,h.size,h.flags&1,h.crc);
		for (unsigned i=0;i<len;i+=64) {
			char hex[129];
			bin2hex(shot_data+i,MIN(64u,len-i),hex,sizeof(hex));
			shell_print(sh,"ZD %s",hex);
		}
		shell_print(sh,"ZEND %u",len);
	}
	memset(shot_data,0,sizeof(shot_data));
	k_mutex_unlock(&shot_export);
	return rc;
}
SHELL_CMD_REGISTER(zshot,NULL,"Screenshots: list or get HEX_ID HEX_OFFSET",shot_cmd);
#endif

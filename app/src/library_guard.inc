// Called under disk_lock after cloud_open has verified the legacy file,
// B UUID, controller state and clean ext4. Never write GPT or the guards.
static int library_guard(void)
{
	const uint8_t *p = (const uint8_t *)block;
	int rc = gpt_read(1);
	if (rc) return rc;
	if (memcmp(p,"EFI PART",8) || sys_get_le64(p+72)!=2 ||
	    sys_get_le32(p+80)<3 || sys_get_le32(p+84)!=128) return -EXDEV;
	rc = gpt_read(2);
	if (rc) return rc;
	if (sys_get_le64(p+288)!=B_START || sys_get_le64(p+296)!=B_START+B_COUNT-1 ||
	    LIB_LAST>=B_COUNT) return -EXDEV;
	rc = sector(2, block, false);
	if (rc) return rc;
	if (sys_get_le32(p+4)!=142889 || sys_get_le32(p+336)!=0 ||
	    sys_get_le32(p+24)!=2 || sys_get_le32(p+4)>=LIB_FIRST/8) return -EXDEV;
	rc = sector(LIB_FIRST,block,false);
	if (rc) return rc;
	if (memcmp(p,LIB_HEAD,40)) return -ESTALE;
	rc = sector(LIB_LAST,block,false);
	if (rc) return rc;
	return memcmp(p,LIB_FOOT,40) ? -ESTALE : 0;
}

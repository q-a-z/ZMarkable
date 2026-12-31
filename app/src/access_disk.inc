// Access policy uses sectors 4..6 of each settings block. Never overwrite
// the Wi-Fi record at 1..3. Authenticate and read back before publication.
static uint32_t access_seq;
static int access_bank(int bank,bool write){
 for(unsigned i=0;i<3;i++){
  int rc=sector((FILE_BLOCK+bank)*8+4+i,cipher+i*128,write);
  if(rc)return rc;
 }
 return 0;
}
int access_disk(void *data,size_t size,bool write){
 if(size>PLAIN-8 || prefs_state()<=0)return -EIO;
 k_mutex_lock(&disk_lock,K_FOREVER);
 int rc=verify_file();
 if(rc)goto done;
 if(!write){
  bool used=false;
  access_seq=0;
  for(int bank=0;bank<2;bank++){
   rc=access_bank(bank,false);if(rc)goto done;
   bool empty=true;
   for(size_t j=0;j<ARRAY_SIZE(cipher);j++)if(cipher[j])empty=false;
   if(empty)continue;
   used=true;
   if(wrap(false,cipher,plain)||memcmp(plain,"ZAK1",4)){rc=-EBADMSG;goto done;}
   uint32_t n=sys_get_le32(plain+4);
   if(!n||(n&1)!=bank){rc=-EBADMSG;goto done;}
   if(n>access_seq){access_seq=n;memcpy(data,plain+8,size);}
  }
  if(!used)rc=-ENOENT;
 }else{
  uint32_t n=access_seq+1;
  if(!n){rc=-EOVERFLOW;goto done;}
  memset(plain,0,PLAIN);memcpy(plain,"ZAK1",4);
  sys_put_le32(n,plain+4);memcpy(plain+8,data,size);
  memset(cipher,0,sizeof(cipher));
  rc=wrap(true,plain,cipher);
  if(!rc)rc=access_bank(n&1,true);
  if(!rc)rc=access_bank(n&1,false);
  if(!rc)rc=wrap(false,cipher,plain);
  if(!rc&&(memcmp(plain,"ZAK1",4)||sys_get_le32(plain+4)!=n||memcmp(plain+8,data,size)))rc=-EIO;
  if(!rc)access_seq=n;
 }
done:
 rc=finish(rc);
 k_mutex_unlock(&disk_lock);
 return rc;
}

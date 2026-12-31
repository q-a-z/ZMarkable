// Public keys only. A paired Web peer can propose a key, never approve it.
#include <zephyr/sys/base64.h>
#include <zephyr/sys/byteorder.h>
#include <psa/crypto.h>
#include <stdio.h>
extern int access_disk(void *,size_t,bool);
static K_MUTEX_DEFINE(access_lock);
static K_SEM_DEFINE(access_work,0,1);
static struct access_record {
 uint16_t port;
 uint8_t usb_only, disable_owner;
 char user[24];
 uint16_t length;
 uint8_t der[416];
 char fingerprint[45];
} policy={.port=22,.user="zmarkable"}, proposed;
static struct access_record incoming;
static int64_t expiry;
static atomic_t access_rev, applying;
static atomic_t available;
static int last_change;
static int pending_id;
int access_revision(void){return atomic_get(&access_rev);}
static bool username_ok(const char *s){
 if(!s[0]||s[0]=='-'||strnlen(s,24)>=24)return false;
 return strspn(s,"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")==strlen(s);
}
static int access_load(void){
 struct access_record loaded=policy;
 int rc=access_disk(&loaded,sizeof loaded,false);
 if(rc && rc!=-ENOENT)return rc;
 if(!username_ok(loaded.user)||!loaded.port||loaded.length>sizeof loaded.der||loaded.fingerprint[44])return -EINVAL;
 k_mutex_lock(&access_lock,K_FOREVER);
 policy=loaded;
 k_mutex_unlock(&access_lock);
 atomic_set(&available,1);return 0;
}
static void expire_offer(void){
 if(expiry && k_uptime_get()>=expiry){expiry=0;memset(&incoming,0,sizeof incoming);atomic_inc(&access_rev);}
}
// OpenSSH wire form. Only canonical positive RSA mpints, e=65537.
int access_offer(const char *text,char *reply){
 if(!text||strlen(text)>560)return -EINVAL;
 uint8_t raw[420],hash[32];size_t n=0,out=0;
 static const uint8_t prefix[]={0,0,0,7,'s','s','h','-','r','s','a',0,0,0,3,1,0,1};
 if(base64_decode(raw,sizeof raw,&n,text,strlen(text)) || (n!=279&&n!=407) ||
   memcmp(raw,prefix,sizeof prefix)||sys_get_be32(raw+18)!=n-22||
   raw[22]||!(raw[23]&128)||!(raw[n-1]&1))return -EINVAL;
 if(psa_hash_compute(PSA_ALG_SHA_256,raw,n,hash,sizeof hash,&out)||out!=32)return -EIO;
 k_mutex_lock(&access_lock,K_FOREVER);
 expire_offer();
 int rc=-EBUSY;
 if(atomic_get(&available)&&!expiry&&!atomic_get(&applying)){
  memset(&incoming,0,sizeof incoming);
  uint8_t *d=incoming.der;
  size_t mod=n-22;
  d[0]=0x30;d[1]=0x82;sys_put_be16(mod+9,d+2);
  d[4]=2;d[5]=0x82;sys_put_be16(mod,d+6);memcpy(d+8,raw+22,mod);
  memcpy(d+8+mod,"\x02\x03\x01\x00\x01",5);
  incoming.length=mod+13;
  if(!base64_encode(incoming.fingerprint,sizeof incoming.fingerprint,&out,hash,32)&&out==44){
   incoming.fingerprint[43]=0;
   strcpy(reply,incoming.fingerprint);
   expiry=k_uptime_get()+180000;
   pending_id=(pending_id==INT32_MAX?1:pending_id+1);
   atomic_inc(&access_rev);rc=0;
  }
 }
 k_mutex_unlock(&access_lock);
 return rc;
}
int access_view(int *v,char *user,char *fp,char *waiting){
 k_mutex_lock(&access_lock,K_FOREVER);
 expire_offer();
 v[0]=policy.port;v[1]=policy.usb_only;v[2]=policy.disable_owner;
 v[3]=pending_id;v[4]=last_change;v[5]=atomic_get(&applying);
 v[6]=!!zm_owner.pem[0];
 memcpy(user,policy.user,24);
 memcpy(fp,policy.fingerprint,44);
 if(expiry)memcpy(waiting,incoming.fingerprint,44);
 k_mutex_unlock(&access_lock);
 return atomic_get(&available);
}
int access_change(int op,int id,const char *value){
 k_mutex_lock(&access_lock,K_FOREVER);
 expire_offer();
 int rc=-EINVAL;
 if(!atomic_get(&available)||atomic_get(&applying)||atomic_get(&phase)<5){rc=-EBUSY;goto out;}
 proposed=policy;
 switch(op){
 case 1:
  if(!expiry||id!=pending_id)goto out;
  proposed.length=incoming.length;
  memcpy(proposed.der,incoming.der,sizeof proposed.der);
  memcpy(proposed.fingerprint,incoming.fingerprint,sizeof proposed.fingerprint);
  break;
 case 2:
  if(!expiry||id!=pending_id)goto out;
  expiry=0;memset(&incoming,0,sizeof incoming);rc=0;goto out;
 case 3:
  memset(proposed.der,0,sizeof proposed.der);proposed.length=0;
  memset(proposed.fingerprint,0,sizeof proposed.fingerprint);break;
 case 4:
  if(!username_ok(value))goto out;
  strcpy(proposed.user,value);break;
 case 5:
  if(id<1||id>65535||id==8443)goto out;
  proposed.port=id;break;
 case 6: proposed.usb_only=!policy.usb_only;break;
 case 7: if(!zm_owner.pem[0])goto out;proposed.disable_owner=!policy.disable_owner;break;
 default:goto out;
 }
 atomic_set(&applying,1);last_change=0;rc=0;k_sem_give(&access_work);
out:
 atomic_inc(&access_rev);k_mutex_unlock(&access_lock);return rc;
}

#include <zephyr/shell/shell_uart.h>
// USB shell receives short, numbered chunks. Only the local touch UI can
// authorize the resulting key. No pairing secret or private data on CDC.
static atomic_t local_offer;
static int offer_chunk(const struct shell *sh,size_t n,char **v){
 static char data[561];
 static unsigned cursor;
 if(sh!=shell_backend_uart_get_ptr()||n!=3)return -EPERM;
 if(!strcmp(v[1],"end")){
  char fp[45]={0};
  int rc=access_offer(data,fp);
  memset(data,0,sizeof data);cursor=0;
  if(rc){shell_print(sh,"ZKEY rejected %d",rc);return rc;}
  atomic_set(&local_offer,pending_id);atomic_inc(&access_rev);
  shell_print(sh,"ZKEY pending %s",fp);
  return 0;
 }
 if(!strcmp(v[1],"0"))cursor=0;
 char pos[8];snprintf(pos,sizeof pos,"%u",cursor);
 size_t len=strlen(v[2]);
 if(strcmp(pos,v[1])||!len||len>120||cursor+len>=sizeof data)return -EINVAL;
 memcpy(data+cursor,v[2],len+1);cursor+=len;
 shell_print(sh,"ZKEY offset %u",cursor);
 return 0;
}
int access_local(void){return atomic_get(&local_offer);}
SHELL_CMD_ARG_REGISTER(zkey,NULL,"Offer a public key via USB",offer_chunk,3,0);

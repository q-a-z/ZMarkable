// Device-local HTTPS. No persistent credentials or cloud requests.
#include <mbedtls/x509_crt.h>
#include <mbedtls/pk.h>
#include <strings.h>
#include <stdlib.h>
static const unsigned char web_page[]={
#include "web_html.inc"
};
static unsigned char web_cert[1024],web_key[512];
static char web_fp[65];
static int web_stage,web_error;
static int web_identity(void){
 web_stage=1;
 int err=psa_crypto_init();
 if(err)return err;
 psa_key_attributes_t a=PSA_KEY_ATTRIBUTES_INIT;
 psa_key_id_t id=0;
 psa_set_key_type(&a,PSA_KEY_TYPE_ECC_KEY_PAIR(PSA_ECC_FAMILY_SECP_R1));
 psa_set_key_bits(&a,256);
 psa_set_key_usage_flags(&a,PSA_KEY_USAGE_EXPORT|PSA_KEY_USAGE_SIGN_HASH|PSA_KEY_USAGE_VERIFY_HASH);
 psa_set_key_algorithm(&a,PSA_ALG_ECDSA(PSA_ALG_SHA_256));
 web_stage=2;
 err=psa_generate_key(&a,&id);
 if(err)return err;
 mbedtls_pk_context pk;
 mbedtls_pk_init(&pk);
 mbedtls_x509write_cert crt;
 mbedtls_x509write_crt_init(&crt);
 int rc=-EIO;
 uint8_t serial[16],hash[32];
 web_stage=3;
 rc=mbedtls_pk_copy_from_psa(id,&pk);
 if(rc)goto end;
 web_stage=4;
 rc=psa_generate_random(serial,sizeof(serial));
 if(rc)goto end;
 rc=-EIO;
 web_stage=5;
 serial[0]=1;
 mbedtls_x509write_crt_set_md_alg(&crt,MBEDTLS_MD_SHA256);
 mbedtls_x509write_crt_set_subject_key(&crt,&pk);
 mbedtls_x509write_crt_set_issuer_key(&crt,&pk);
 if(mbedtls_x509write_crt_set_subject_name(&crt,"CN=ZMarkable")||
    mbedtls_x509write_crt_set_issuer_name(&crt,"CN=ZMarkable")||
    mbedtls_x509write_crt_set_validity(&crt,"20250101000000","20491231235959")||
    mbedtls_x509write_crt_set_serial_raw(&crt,serial,sizeof(serial)))goto end;
 int n=mbedtls_x509write_crt_der(&crt,web_cert,sizeof(web_cert));
 int k=mbedtls_pk_write_key_der(&pk,web_key,sizeof(web_key));
 if(n<=0){web_stage=6;rc=n?n:-EIO;goto end;}
 if(k<=0){web_stage=7;rc=k?k:-EIO;goto end;}
 web_stage=8;
 uint8_t *der=web_cert+sizeof(web_cert)-n;
 if(digest(der,n,hash))goto end;
 hexstr(hash,web_fp);
 web_stage=9;
 rc=tls_credential_add(88,TLS_CREDENTIAL_PUBLIC_CERTIFICATE,der,n);
 if(rc)goto end;
 web_stage=10;
 rc=tls_credential_add(88,TLS_CREDENTIAL_PRIVATE_KEY,web_key+sizeof(web_key)-k,k);
 if(rc)goto end;
 web_stage=11;
 rc=0;
end:
 psa_destroy_key(id);
 mbedtls_pk_free(&pk);
 mbedtls_x509write_crt_free(&crt);
 return rc;
}

extern void web_wifi(char out[16]);
static K_MUTEX_DEFINE(web_lock);
static K_SEM_DEFINE(web_start,0,1);
static atomic_t web_epoch,web_ready;
static unsigned web_seq,web_errors;
static char web_pin[6],web_token[65];
static int64_t web_until;
static void web_off(void){
 atomic_clear(&web_epoch);
 clear(web_pin,sizeof web_pin);
 clear(web_token,sizeof web_token);
}
int web_control(int action,char *out){
 k_mutex_lock(&web_lock,K_FOREVER);
 int rc=0;
 if(action<0 || (action && atomic_get(&web_epoch))) web_off();
 else if(action){
  uint32_t pin;
  if(!atomic_get(&web_ready)||psa_generate_random((uint8_t*)&pin,sizeof pin))rc=-1;
  else{
   snprintf(web_pin,sizeof web_pin,"%05u",pin%100000u);
   web_errors=0;
   web_until=k_uptime_get()+300000;
   atomic_set(&web_epoch,++web_seq);
   k_sem_give(&web_start);
  }
 }
 if(atomic_get(&web_epoch)){
  rc=1;
  if(out){
   web_wifi(out);
   snprintf(out+16,16,"%s",web_pin[0]?web_pin:"Paired");
   snprintf(out+32,24,"%.16s",web_fp);
  }
 }
 k_mutex_unlock(&web_lock);
 return rc;
}
#ifdef FERRARI_WEB_TEST
#include <zephyr/shell/shell_uart.h>
static int web_diag(const struct shell *s,size_t n,char **v){
 if(s!=shell_backend_uart_get_ptr())return -EPERM;
 char info[64]={0};
 if(n==2&&!strcmp(v[1],"off"))web_control(-1,NULL);
 if(n==2&&!strcmp(v[1],"on")&&!atomic_get(&web_epoch))web_control(1,NULL);
 int on=web_control(0,info);
 shell_print(s,"web stage=%d rc=%d",web_stage,web_error);
 shell_print(s,"web ready=%d on=%d ip=%s pin=%s sha=%s",(int)atomic_get(&web_ready),on,info,info+16,web_fp);
 return 0;
}
SHELL_CMD_ARG_REGISTER(webtest,NULL,"Web test",web_diag,1,1);
#endif
static int web_fd,web_gen;
static bool web_live(void){return web_gen && web_gen==atomic_get(&web_epoch);}
static int web_write(const void *src,size_t len){
 const uint8_t *p=src;
 while(len && web_live()){
  int n=zsock_send(web_fd,p,MIN(len,8192),0);
  if(n<=0)return -EIO;
  len-=n;p+=n;
 }
 return len?-ECANCELED:0;
}
static int web_header(int status_code,const char *type,size_t len){
 char hdr[512];
 int n=snprintf(hdr,sizeof hdr,"HTTP/1.1 %d %s\r\nContent-Length: %zu\r\nContent-Type: %s\r\n"
  "Cache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n"
  "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n",
  status_code,status_code==200?"OK":"Error",len,type);
 return web_write(hdr,n);
}
static int web_reply(int st,const char *body){
 size_t len=strlen(body);
 TRY(web_header(st,"application/json",len));
 return web_write(body,len);
}
struct web_request{
 char *route,*token,*pin,*title;
 uint32_t id,dest,seq,len;
 size_t have;
 uint8_t *body;
};
static int web_number(const char *v,uint32_t *out){
 if(!*v || strlen(v)>10 || strspn(v,"0123456789")!=strlen(v))return -EINVAL;
 unsigned long long x=strtoull(v,NULL,10);
 if(x>UINT32_MAX)return -EINVAL;
 *out=x;return 0;
}
static int web_parse(char *raw,size_t used,struct web_request *r){
 char *end=strstr(raw,"\r\n\r\n");
 if(!end||end+4>raw+used)return -EINVAL;
 r->body=(uint8_t*)end+4;r->have=raw+used-(char*)r->body;
 *end=0;
 char *save=NULL;
 r->route=strtok_r(raw,"\r\n",&save);
 if(!r->route)return -EINVAL;
 bool length=false;
 for(char *p;(p=strtok_r(NULL,"\r\n",&save));){
  char *v=strchr(p,':');
  if(!v)return -EINVAL;
  *v++=0;
  while(*v==' '||*v=='\t')v++;
  if(!strcasecmp(p,"Content-Length")){
   if(length)return -EINVAL;
   length=true;TRY(web_number(v,&r->len));
  }else if(!strcasecmp(p,"Transfer-Encoding"))return -EINVAL;
  else if(!strcasecmp(p,"X-Code"))r->pin=v;
  else if(!strcasecmp(p,"X-Session"))r->token=v;
  else if(!strcasecmp(p,"X-Name"))r->title=v;
  else if(!strcasecmp(p,"X-Id")){TRY(web_number(v,&r->id));}
  else if(!strcasecmp(p,"X-Dest")){TRY(web_number(v,&r->dest));}
  else if(!strcasecmp(p,"X-Revision")){TRY(web_number(v,&r->seq));}
 }
 return r->have>r->len?-EINVAL:0;
}
static bool web_equal(const char *a,const char *b,size_t n){
 if(!a||strlen(a)!=n||strlen(b)!=n)return false;
 volatile unsigned diff=0;
 for(unsigned i=0;i<n;i++)diff|=a[i]^b[i];
 return !diff;
}
static int web_auth(struct web_request *r){
 int ok=0;
 char reply[65]={0};
 k_mutex_lock(&web_lock,K_FOREVER);
 if(web_live()&&k_uptime_get()<web_until){
  if(!strcmp(r->route,"POST /api/login HTTP/1.1")&&web_pin[0]){
   uint8_t key[32];
   if(web_equal(r->pin,web_pin,5)&&!psa_generate_random(key,32)){
    hexstr(key,web_token);clear(key,32);clear(web_pin,sizeof web_pin);
    strcpy(reply,web_token);ok=1;
   }else if(++web_errors>=5)web_off();
  }else if(web_equal(r->token,web_token,64))ok=2;
  if(ok)web_until=k_uptime_get()+1800000;
 }
 k_mutex_unlock(&web_lock);
 if(ok!=2)web_reply(ok?200:401,ok?reply:"Pair again");
 clear(reply,sizeof reply);
 return ok;
}


#include "web_mirror.inc"
#include "web_library.inc"
static void web_serve(void){
 char raw[8193]={0};
 size_t used=0;
 while(web_live()&&!strstr(raw,"\r\n\r\n")){
  int n=zsock_recv(web_fd,raw+used,sizeof(raw)-1-used,0);
  if(n<=0)return;
  used+=n;
  if(used==sizeof(raw)-1&&!strstr(raw,"\r\n\r\n"))return;
 }
 struct web_request r={.id=UINT32_MAX,.dest=UINT32_MAX};
 if(web_parse(raw,used,&r)){web_reply(400,"Invalid request");return;}
 if(!strcmp(r.route,"GET / HTTP/1.1")){
  if(!web_header(200,"text/html; charset=utf-8",sizeof web_page))web_write(web_page,sizeof web_page);
  return;
 }
 if(web_auth(&r)!=2)return;
#ifdef ZM_OWNER_PROFILE
 if(!strcmp(r.route,"POST /api/ssh-key HTTP/1.1")){
  extern int access_offer(const char *,char *);
  char fp[45]={0};
  int code=access_offer(r.title,fp);
  if(code)web_reply(code==-EBUSY?409:400,code==-EBUSY?"Review the pending key on your tablet first.":"Expected one RSA public key (2048 or 3072 bits, exponent 65537).");
  else web_reply(200,fp);
  return;
 }
#endif
 if(!strcmp(r.route,"POST /api/logout HTTP/1.1")){
  web_reply(200,"Disconnected");
  k_mutex_lock(&web_lock,K_FOREVER);
  if(web_live())web_off();
  k_mutex_unlock(&web_lock);
  return;
 }
 if(!strcmp(r.route,"GET /api/frame HTTP/1.1")||!strcmp(r.route,"POST /api/touch HTTP/1.1")){mirror_route(&r);return;}
 if(atomic_get(&phase)==0||atomic_get(&phase)==-2||!atomic_cas(&busy,0,1)){
  web_reply(503,"Library busy. Refresh and retry.");return;
 }
 int catalog_rc=index_error;
 int rc=catalog_rc?-EIO:web_library(&r);
 atomic_clear(&busy);
 if(rc<0&&rc!=-ECANCELED){
  switch(rc){
   case -EEXIST:web_reply(409,"Name already in use");break;
   case -ESTALE:web_reply(409,"Library changed. Refresh first.");break;
   case -ENOSPC:web_reply(507,"Insufficient library space");break;
   case -ENOTEMPTY:web_reply(409,"Move the contents first, including items in Trash");break;
   case -EBUSY:web_reply(423,"Storage or editor busy. Refresh before retrying.");break;
   case -ENOENT:web_reply(404,"Not available on device");break;
   case -ENOTSUP:case -EBADMSG:web_reply(422,"Unsupported or unreadable book");break;
   case -EINVAL:web_reply(400,"Invalid name or destination");break;
   default:
    atomic_set(&web_last_storage_rc,catalog_rc?catalog_rc:rc);
    atomic_inc(&web_storage_errors);
    web_reply(500,"Storage error. Check library before retrying.");
  }
 }
 clear(raw,sizeof raw);
}
static int web_listen(void){
 int fd=zsock_socket(NET_AF_INET,NET_SOCK_STREAM,NET_IPPROTO_TLS_1_2);
 const sec_tag_t tag=88;
 struct net_sockaddr_in addr={.sin_family=NET_AF_INET,.sin_port=net_htons(8443)};
 if(fd<0)return -errno;
 int one=1;
 zsock_setsockopt(fd,ZSOCK_SOL_SOCKET,ZSOCK_SO_REUSEADDR,&one,sizeof one);
 if(zsock_setsockopt(fd,ZSOCK_SOL_TLS,ZSOCK_TLS_SEC_TAG_LIST,&tag,sizeof tag)||
    zsock_bind(fd,(struct net_sockaddr*)&addr,sizeof addr)||zsock_listen(fd,3)){
  int rc=-errno;zsock_close(fd);return rc;
 }
 return fd;
}
static void web_worker(void *a,void *b,void *c){
 // SSH configures the USB address and brings up the HCI entropy source.
 extern int ssh_state(void);
 while(!atomic_get(&phase)||ssh_state()<3)k_msleep(200);
 int rc=web_identity();
 web_error=rc;
 if(rc){atomic_set(&web_ready,0);printk("Web identity failed %d\n",rc);return;}
 atomic_set(&web_ready,1);
 for(;;){
  k_sem_take(&web_start,K_FOREVER);
  web_gen=atomic_get(&web_epoch);
  if(!web_gen)continue;
  int fd=web_listen();
  if(fd<0){web_stage=12;web_error=fd;printk("Web listen failed %d\n",fd);web_control(-1,NULL);continue;}
  while(web_live()){
   k_mutex_lock(&web_lock,K_FOREVER);
   if(web_live()&&k_uptime_get()>=web_until)web_off();
   k_mutex_unlock(&web_lock);
   struct zsock_pollfd pollfd={.fd=fd,.events=ZSOCK_POLLIN};
   if(zsock_poll(&pollfd,1,300)<=0)continue;
   web_fd=zsock_accept(fd,NULL,NULL);
   if(web_fd<0)continue;
   struct zsock_timeval tv={.tv_sec=8};
   zsock_setsockopt(web_fd,ZSOCK_SOL_SOCKET,ZSOCK_SO_RCVTIMEO,&tv,sizeof tv);
   zsock_setsockopt(web_fd,ZSOCK_SOL_SOCKET,ZSOCK_SO_SNDTIMEO,&tv,sizeof tv);
   web_serve();
   zsock_close(web_fd);
  }
  zsock_close(fd);
 }
}
K_THREAD_DEFINE(zweb,262144,web_worker,NULL,NULL,NULL,8,0,3500);


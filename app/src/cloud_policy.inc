#define SYNC_POLICY 1
// Policy and history share neither the token nor the catalog commit record.
// Both profile preferences live on the primary volume, even while using the alternate.
#define POLICY_POS(b) (UI_POS(b)-12288u)
BUILD_ASSERT(sizeof(struct catalog)+512+8192 <= POLICY_POS(0));
struct sync_event { int32_t when, result, http, done; };
struct sync_profile {
 uint8_t option[16];
 // Catalog entries are append-only. Check ID fingerprints before applying exceptions.
 uint8_t except[DOCS][8];
 struct sync_event log[6];
};
struct sync_record {
 uint32_t seq, active;
 char binding[16], host[96];
 struct sync_profile profile[2];
};
BUILD_ASSERT(sizeof(struct sync_record)+512 <= 12288);
static struct sync_record prefs_sync, candidate;
static K_MUTEX_DEFINE(policy_lock);
static atomic_t cancel_sync, running_sync, battery_level = -1;
static bool committing;
static int64_t next_auto;
static unsigned failures;
static bool history_pending;
static int history_error;
static bool automatic;
static int flush_history(void);
static uint32_t kinds[DOCS], parents[DOCS];
#define PROFILE (prefs_sync.profile[alternate])
#define OPT(i) (PROFILE.option[i])
static const uint8_t limits[]={1,4,1,1,1,1,1,4,3,3,1,1,1,1,3,1};
static const int minutes[]={0,5,15,30,60};
static const unsigned caps[]={0,64,256,1024,4096};
static const int battery_min[]={0,10,25,50};
static const int reserves[]={0,64,256,1024};
static const int retries[]={0,1,3,5};
extern int sync_sleeping(void);
void sync_power(int level){atomic_set(&battery_level,level);}
static bool read_request(int method,const char *url,size_t length){
 return method==HTTP_GET||(method==HTTP_POST&&!strcmp(url,"/token/json/2/user/new")&&!length);
}
static bool valid_host(const char *s){
 size_t run=0; bool dot=false;
 for(size_t i=0;s[i];i++){
  char c=s[i];
  if(c=='.'){if(!run||s[i-1]=='-')return false;dot=true;run=0;continue;}
  if(!((c>='a'&&c<='z')||(c>='0'&&c<='9')||(c=='-'&&run)))return false;
  if(++run>63)return false;
 }
 return dot && run && s[strlen(s)-1]!='-';
}
static int policy_load(void){
 bool used=false;
 for(unsigned b=0;b<2;b++){
  struct stamp st; uint8_t hash[32];
  TRY(primary_io(POLICY_POS(b),&st,sizeof(st),false));
  if(!st.seq&&!st.size)continue;
  used=true;
  if(st.size!=sizeof(candidate)||st.seq<=prefs_sync.seq||st.seq%2!=b)continue;
  TRY(primary_io(POLICY_POS(b)+512,&candidate,sizeof(candidate),false));
  TRY(digest(&candidate,sizeof(candidate),hash));
  if(memcmp(st.hash,hash,32)||candidate.seq!=st.seq||memcmp(candidate.binding,primary_binding,16))continue;
  prefs_sync=candidate;
 }
 if(used&&!prefs_sync.seq)return -EBADMSG;
 if(prefs_sync.active>1||prefs_sync.host[95])return -EBADMSG;
 for(unsigned i=0;i<sizeof(limits);i++)
  for(unsigned j=0;j<2;j++) if(prefs_sync.profile[j].option[i]>limits[i])return -EBADMSG;
 if(prefs_sync.active){
#ifdef FERRARI_CLOUD_ALT
  uint8_t hash[32];
  if(!valid_host(prefs_sync.host))return -EINVAL;
  TRY(digest(prefs_sync.host,strlen(prefs_sync.host),hash));
  memcpy(alt_binding,hash,16);
  endpoint=prefs_sync.host;alternate=true;
#else
  return -ENOTSUP;
#endif
 }
 return 0;
}
static int policy_save(void){
 if(prefs_sync.seq==UINT32_MAX)return -EOVERFLOW;
 candidate.seq=prefs_sync.seq+1;
 memcpy(candidate.binding,primary_binding,16);
 uint32_t pos=POLICY_POS(candidate.seq%2);
 struct stamp st={.seq=candidate.seq,.size=sizeof(candidate)},check;
 TRY(digest(&candidate,sizeof(candidate),st.hash));
 TRY(primary_io(pos+512,&candidate,sizeof(candidate),true));
 TRY(primary_io(pos+512,&candidate,sizeof(candidate),false));
 uint8_t h[32]; TRY(digest(&candidate,sizeof(candidate),h));
 if(memcmp(h,st.hash,32))return -EIO;
 TRY(primary_io(pos,&st,sizeof(st),true));
 TRY(primary_io(pos,&check,sizeof(check),false));
 if(memcmp(&check,&st,sizeof(st)))return -EIO;
 prefs_sync=candidate;
 return 0;
}
static bool excluded(unsigned i){
 uint8_t h[32];
 if(i>=db.n)return false;
 if(digest(db.docs[i].id,strlen(db.docs[i].id),h))return true;
 return !memcmp(h,PROFILE.except[i],8);
}
static bool included(unsigned i){
 for(unsigned depth=0; i<db.n;depth++){
  if(depth>=DOCS||excluded(i))return false;
  i=parents[i];
 }
 return true;
}
static bool allowed_kind(unsigned k){return k<2 || k>4 || !OPT(k+1);}
static bool send_doc(unsigned i){
 // Local Web imports use the custom UUID version 8 namespace.
 if(!db.docs[i].base[0] && db.docs[i].id[14]=='8')return false;
 return included(i)&&allowed_kind(kinds[i])&&(!OPT(15)||db.docs[i].pinned);
}
// All changed metadata is read before any bodies. Resolve the incoming
// ancestry separately so a moved or newly added file inherits exclusions.
static char incoming_parent[DOCS][64];
static bool remote_included(unsigned i){
 for(unsigned depth=0;i<work.n;depth++){
  if(depth>=DOCS||excluded(i))return false;
  const char *id=incoming_parent[i];
  if(!id[0])return true;
  unsigned parent=0;
  while(parent<work.n&&strcmp(work.docs[parent].id,id))parent++;
  if(parent==work.n)return false;
  i=parent;
 }
 return true;
}
static bool fetch_body(struct doc *d,int n){
 unsigned i=d-work.docs,k=i<db.n?kinds[i]:2;
 uint64_t len=0;
 for(int j=0;j<n;j++){
  len+=files[j].size;
  if(member(d,files[j].name,".pdf"))k=3;
  if(member(d,files[j].name,".epub"))k=4;
 }
 return !OPT(6)&&allowed_kind(k)&&remote_included(i)&&(!OPT(15)||d->pinned)&&
  (!OPT(7)||len<=1024ull*caps[OPT(7)]);
}
static int change_policy(int key,int v,const char *s,int n){
 candidate=prefs_sync;
 struct sync_profile *p=&candidate.profile[alternate];
 if(key>=0&&key<16){
  if(v<0||v>limits[key])return -EINVAL;
  p->option[key]=v;
 }else if(key==16){
  if(v<0||(unsigned)v>=db.n)return -EINVAL;
  uint8_t h[32];TRY(digest(db.docs[v].id,strlen(db.docs[v].id),h));
  if(excluded(v))memset(p->except[v],0,8);else memcpy(p->except[v],h,8);
 }else if(key==17){
  if(!primary_host[0])return -ENOTCONN;
#ifdef FERRARI_CLOUD_ALT
  if(v!=0&&v!=1)return -EINVAL;
  if(v&&n){
   if(!s||n<1||n>=96||memchr(s,0,n))return -EINVAL;
   char host[96]={0};memcpy(host,s,n);
   if(!valid_host(host)||!strcmp(host,primary_host))return -EINVAL;
   if(candidate.host[0]&&strcmp(candidate.host,host))return -EPERM;
   memcpy(candidate.host,host,96);
  }
  if(v&&!candidate.host[0])return -EINVAL;
  candidate.active=v;
#else
  return -ENOTSUP;
#endif
 }else if(key==18)memset(p->log,0,sizeof(p->log));
 else if(key==19){memset(p->option,0,sizeof(p->option));memset(p->except,0,sizeof(p->except));}
 else return -EINVAL;
 return policy_save();
}
int sync_set(int key,int v,const char *s,int n){
 if(key==20){if(!atomic_get(&running_sync))return -EBUSY;atomic_set(&cancel_sync,1);return 0;}
 if(!atomic_cas(&busy,0,1))return -EBUSY;
 k_mutex_lock(&policy_lock,K_FOREVER);
 int rc=flush_history();
 if(!rc)rc=change_policy(key,v,s,n);
 if(!rc){failures=0;next_auto=k_uptime_get()+60000LL*minutes[OPT(1)];}
 k_mutex_unlock(&policy_lock);
 atomic_clear(&busy);atomic_inc(&revision);return rc;
}
void sync_state(int32_t *p,char *host,int idx){
 k_mutex_lock(&policy_lock,K_FOREVER);
 for(int i=0;i<16;i++)p[i]=OPT(i);
 p[16]=alternate;p[17]=prefs_sync.active;p[18]=atomic_get(&running_sync);
#ifdef FERRARI_CLOUD_READ_ONLY
 p[19]=1;
#endif
 k_mutex_lock(&db_lock,K_FOREVER);
 p[20]=(END-db.tail)/1024;
 for(unsigned i=0;i<db.n;i++){
  p[21]+=!!strcmp(db.docs[i].local,db.docs[i].base);
  p[22]+=db.docs[i].conflict;p[23]+=db.docs[i].partial;
 }
 if(idx>=0&&(unsigned)idx<db.n)p[24]=excluded(idx)?1:!included(idx)?2:0;
 k_mutex_unlock(&db_lock);
 p[25]=prefs_sync.host[0]!=0;p[26]=atomic_get(&battery_level);p[27]=failures;
 memcpy(p+28,PROFILE.log,sizeof(PROFILE.log));
 snprintf(host,96,"%s",endpoint);
#ifdef FERRARI_CLOUD_ALT
 p[52]=1;
#endif
 p[53]=history_pending ? -1 : (int32_t)prefs_sync.seq;
 k_mutex_unlock(&policy_lock);
}
static bool auto_due(void){
 if(!endpoint[0])return false;
 if(!atomic_get(&paired)||!OPT(1)||OPT(0)||history_pending||
    k_uptime_get()<next_auto||!cloud_online()||(!OPT(10)&&sync_sleeping())||
    (OPT(8)&&atomic_get(&battery_level)<battery_min[OPT(8)]))return false;
 for(unsigned i=0;i<db.n;i++)if(db.docs[i].conflict)return false;
 return true;
}
// Retrying a local snapshot writes identical bytes and the same sequence.
// No remote operation is repeated when the history bank is unavailable.
static int flush_history(void){
 if(!history_pending)return 0;
 candidate=prefs_sync;
 history_error=policy_save();
 history_pending=history_error!=0;
 return history_error;
}
static int record_result(int rc){
 k_mutex_lock(&policy_lock,K_FOREVER);
 candidate=prefs_sync;
 struct sync_event *log=candidate.profile[alternate].log;
 memmove(log+1,log,5*sizeof(*log));
 // Encode the source in the unused high bit of the nonnegative count.
 log[0]=(struct sync_event){time(NULL),rc,atomic_get(&status),atomic_get(&done_docs)|(automatic?0x10000:0)};
 failures=rc?failures+1:0;
 bool retry=rc && rc!=-ECANCELED && failures<=(unsigned)retries[OPT(14)];
 next_auto=k_uptime_get()+60000LL*(retry?MIN((unsigned)minutes[OPT(1)],1u<<MIN(failures,5u)):minutes[OPT(1)]);
 if(!retry)failures=0;
 memcpy(PROFILE.log,log,sizeof(PROFILE.log));
 history_pending=true;
 int saved=flush_history();
 k_mutex_unlock(&policy_lock);return saved;
}

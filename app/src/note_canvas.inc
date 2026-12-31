// Coordinates are signed, in 1/256 of a native pixel. The origin is the
// upper left of the original sheet (excluding the 184-row system bar).
// Caller owns bitmap_lock. Only the note worker and pen thread (under
// note_free) can change the active viewport or its comparison snapshot.
#define NW 1620
#define NH 1976
struct canvas_header { struct note_view last; uint32_t base,magic; };
_Static_assert(sizeof(struct canvas_header)==32,"canvas header");
static const uint8_t canvas_tag[32]="ZMarkable local draft v2";
static uint8_t baseline[NOTE_LEN];
static struct layer_entry *canvas_entry(unsigned slot){
 for(unsigned i=0;i<LAYER_MAX;i++){
  struct layer_entry *e=&current_dir.pages[i];
  if(e->len&&e->key[31]==slot&&!memcmp(e->key,canvas_tag,31))return e;
 }
 return NULL;
}
static int read_canvas(struct layer_entry *e,struct canvas_header *h,bool restore){
 int len=page_read(e,DOC_CANVAS,restore);
 TRY(len);
 if((unsigned)len<sizeof(*h))return -EBADMSG;
 memcpy(h,packed_layer,sizeof(*h));
 if(h->magic!=0x324d435a||!view_valid(h->last)||h->base>len-sizeof(*h))return -EBADMSG;
 return len;
}
static inline void canvas_set(uint8_t *dst,unsigned idx,unsigned id){
 unsigned mask=1u<<(idx&7);
 for(unsigned k=0;k<3;k++){
  uint8_t *p=dst+idx/8+k*NOTE_PLANE;
  *p=(*p&~mask)|((id>>k&1)?mask:0);
 }
}
// Nearest centre sampling for a half-open world interval. Adjacent spans
// share exactly one edge, also on the negative side of the origin.
static int edge(int64_t delta,unsigned step,int bound){
 delta-=step/2;
 if(delta<=0)return 0;
 if(delta>=(int64_t)bound*step)return bound;
 return (int)((delta+step-1)/step);
}
static void canvas_base(uint8_t *dst,const uint8_t *base,struct note_view v){
 if(!memcmp(&v,&native_view,sizeof(v))){memcpy(dst,base,NOTE_LEN);return;}
 memset(dst,0,NOTE_LEN);
 int x0=edge(-v.x,v.step,NW),x1=edge(NW*UNIT-v.x,v.step,NW);
 int y0=edge(-v.y,v.step,NH),y1=edge(NH*UNIT-v.y,v.step,NH);
 for(int y=y0;y<y1;y++){
  int row=(int)((v.y+y*v.step+v.step/2)/UNIT)*NW;
  for(int x=x0;x<x1;x++){
   unsigned src=row+(v.x+x*v.step+v.step/2)/UNIT;
   unsigned id=pigment_at(base,src,NOTE_PLANE);
   if(id)canvas_set(dst,y*NW+x,id);
  }
 }
}
// A patch contains runs of eight-pixel groups. The mask distinguishes
// untouched pixels from explicit erasure, even on a previously blank page.
static int canvas_project(uint8_t *dst,struct note_view v,unsigned len, unsigned base){
 if(!view_valid(v))return -EINVAL;
 unsigned j=sizeof(struct canvas_header),out=0;
 memset(layer_verify,0,NOTE_LEN);
 while(j<sizeof(struct canvas_header)+base){
  unsigned t=packed_layer[j++],n=(t&127)+1;
  if(n>NOTE_LEN-out)return -EBADMSG;
  if(t<128){
   if(n>sizeof(struct canvas_header)+base-j)return -EBADMSG;
   memcpy(layer_verify+out,packed_layer+j,n);j+=n;
  }
  out+=n;
 }
 if(base&&out!=NOTE_LEN&&out!=NOTE_PLANE)return -EBADMSG;
 canvas_base(dst,layer_verify,v);
 while(j<len){
  struct note_view src;uint32_t bytes;
  if(len-j<sizeof(src)+4)return -EBADMSG;
  memcpy(&src,packed_layer+j,sizeof(src));j+=sizeof(src);
  memcpy(&bytes,packed_layer+j,4);j+=4;
  if(!view_valid(src)||bytes>len-j)return -EBADMSG;
  unsigned end=j+bytes;
  while(j<end){
   if(end-j<4)return -EBADMSG;
   unsigned run;memcpy(&run,packed_layer+j,4);j+=4;
   unsigned off=run&0x7ffff,n=run>>19;
   if(!n||off+n>NOTE_PLANE||4*n>end-j)return -EBADMSG;
   for(unsigned g=off;g<off+n;g++,j+=4){
    unsigned mask=packed_layer[j];
    while(mask){
     unsigned b=__builtin_ctz(mask);mask&=mask-1;
     unsigned pos=g*8+b;
     int64_t x=src.x+(pos%NW)*src.step-v.x,y=src.y+(pos/NW)*src.step-v.y;
     if(x>=NW*v.step||x+src.step<=0||y>=NH*v.step||y+src.step<=0)continue;
     int x0=edge(x,v.step,NW),x1=edge(x+src.step,v.step,NW);
     int y0=edge(y,v.step,NH),y1=edge(y+src.step,v.step,NH);
     unsigned id=pigment_at(packed_layer+j+1,b,1);
     for(int yy=y0;yy<y1;yy++)for(int xx=x0;xx<x1;xx++)canvas_set(dst,yy*NW+xx,id);
    }
   }
  }
 }
 return 0;
}
static int canvas_read_page(unsigned slot,uint8_t *dst,struct note_view *v,bool resume,bool restore){
 // On resume v is an output. The legacy branch supplies native_view and
 // read_canvas validates the persisted v2 view before it is projected.
 if(slot>=NOTE_SLOTS||(!resume&&!view_valid(*v)))return -EINVAL;
 TRY(layer_init());
 if(restore){track_reset(false);opened_revision=opened_points=0;}
 struct layer_entry *e=canvas_entry(slot);
 if(!e){
  uint8_t key[32]="ZMarkable local draft v1";key[31]=slot;
  TRY(bitmap_read(key,layer_verify,NOTE_LEN,restore,NULL));
  if(resume)*v=native_view;
  canvas_base(dst,layer_verify,*v);
  return 0;
 }
 struct canvas_header h;int len=read_canvas(e,&h,restore);TRY(len);
 if(resume)*v=h.last;
 return canvas_project(dst,*v,len,h.base);
}
static int canvas_read(unsigned slot,uint8_t *dst,struct note_view *v,bool resume){
 return canvas_read_page(slot,dst,v,resume,false);
}
// Consecutive saves in one view share a single patch. Retain every
// previous write mask (including erased pixels), but take all pigment
// bits from the final image. Never merge across a camera boundary.
static int compact_tail(unsigned base,unsigned *end)
{
	unsigned j=sizeof(struct canvas_header)+base, cut=*end;
	memset(layer_verify,0,NOTE_PLANE);
	while (j<*end) {
		struct note_view src;
		uint32_t bytes;
		if (*end-j<sizeof(src)+4) return -EBADMSG;
		unsigned at=j;
		memcpy(&src,packed_layer+j,sizeof(src));j+=sizeof(src);
		memcpy(&bytes,packed_layer+j,4);j+=4;
		if (!view_valid(src)||bytes>*end-j) return -EBADMSG;
		if (memcmp(&src,&camera,sizeof(src))) cut=*end;
		else if (cut==*end) cut=at;
		j+=bytes;
	}
	j=cut;
	while (j<*end) {
		j+=sizeof(struct note_view);
		uint32_t bytes;
		memcpy(&bytes,packed_layer+j,4);j+=4;
		unsigned stop=j+bytes;
		while(j<stop) {
			if(stop-j<4) return -EBADMSG;
			uint32_t run;
			memcpy(&run,packed_layer+j,4);j+=4;
			unsigned off=run&0x7ffff,n=run>>19;
			if(!n||off+n>NOTE_PLANE||4*n>stop-j) return -EBADMSG;
			for(unsigned k=0;k<n;k++,j+=4) layer_verify[off+k]|=packed_layer[j];
		}
	}
	*end=cut;
	return 0;
}
static unsigned change_mask(const uint8_t *bits,unsigned g){
 unsigned m=layer_verify[g];
 for(unsigned k=g;k<NOTE_LEN;k+=NOTE_PLANE)m|=bits[k]^baseline[k];
 return m;
}
static int canvas_save(unsigned slot,const uint8_t *bits){
 if(slot>=NOTE_SLOTS||!view_valid(camera))return -EINVAL;
 TRY(layer_init());
 uint8_t old[32]="ZMarkable local draft v1",key[32];
 memcpy(key,canvas_tag,32);key[31]=old[31]=slot;
 struct layer_entry *e=canvas_entry(slot);
 if(!e&&!memcmp(&camera,&native_view,sizeof(camera)))return bitmap_store(old,bits,NOTE_LEN);
 if(!memcmp(bits,baseline,NOTE_LEN))return 0;
 struct canvas_header h={.magic=0x324d435a};
 unsigned j=sizeof(h);
 if(e){
  int len=read_canvas(e,&h,false);TRY(len);j=len;
 }else{
  // Copy only the compressed bitmap, never a nested track or footer.
  TRY(bitmap_read(old,layer_verify,NOTE_LEN,false,&h.base));
  if(h.base>sizeof(packed_layer)-j)return -ENOSPC;
  memmove(packed_layer+j,packed_layer,h.base);j+=h.base;
 }
 TRY(compact_tail(h.base,&j));
 h.last=camera;memcpy(packed_layer,&h,sizeof(h));
 if(sizeof(packed_layer)-j<sizeof(camera)+4)return -ENOSPC;
 memcpy(packed_layer+j,&camera,sizeof(camera));j+=sizeof(camera);
 unsigned mark=j;j+=4;
 for(unsigned g=0;g<NOTE_PLANE;){
  if(!change_mask(bits,g)){g++;continue;}
  unsigned start=g,at=j;
  if(sizeof(packed_layer)-j<4)return -ENOSPC;
  j+=4;
  while(g<NOTE_PLANE&&g-start<8191&&change_mask(bits,g)){
   if(sizeof(packed_layer)-j<4)return -ENOSPC;
   packed_layer[j++]=change_mask(bits,g);
   for(unsigned k=g;k<NOTE_LEN;k+=NOTE_PLANE)packed_layer[j++]=bits[k];
   g++;
  }
  unsigned run=start|((g-start)<<19);memcpy(packed_layer+at,&run,4);
 }
 unsigned bytes=j-mark-4;memcpy(packed_layer+mark,&bytes,4);
 return layer_commit(key,old,j,NOTE_LEN);
}
static struct note_view moved_view(struct note_view v,int fx,int fy,int tx,int ty,int ratio){
 if(ratio<25||ratio>400||fx<0||fx>=NW||tx<0||tx>=NW||fy<0||fy>=2160||ty<0||ty>=2160)return v;
 unsigned step=(v.step*100+ratio/2)/ratio;
 step=step<64?64:step>1024?1024:step;
 struct note_view next={v.x+(int64_t)fx*v.step-(int64_t)tx*step,
 v.y+(int64_t)(fy-184)*v.step-(int64_t)(ty-184)*step,step,0};
 return view_valid(next)?next:v;
}


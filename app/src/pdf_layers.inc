// Serialized local PDF and Note storage. Two checksummed indexes point to
// immutable payloads. Write and verify a new payload before switching banks.
#define LAYER_PLANE (1440u * 1800u / 8)
#define LAYER_RAW (3 * LAYER_PLANE)
// The low bit plane is exactly the legacy bitmap. One checksummed
// record covers all three planes. Old one-plane records read as black.
static inline unsigned pigment_at(const uint8_t *p,unsigned n,unsigned stride){
 unsigned off=n>>3,b=n&7;
 return ((p[off]>>b)&1)|(((p[off+stride]>>b)&1)<<1)|(((p[off+2*stride]>>b)&1)<<2);
}
static inline uint8_t ink_byte(unsigned id){return id>1 ? 239+id : id*255;}
static inline unsigned ink_id(uint8_t v){return v>=241&&v<=246?v-239:v>=128;}
static inline void paint_at(uint8_t *p,unsigned n,unsigned id){
 unsigned mask=1u<<(n&7);
 for(unsigned k=0;k<3;k++){
 uint8_t *v=p+(n>>3)+k*LAYER_PLANE;
 *v=(*v&~mask)|((id>>k&1)?mask:0);
 }
}
#define LAYER_END   (8u << 20)
#define LAYER_START (8192u + 2 * 16384u)
#define LAYER_MAX   200
struct layer_entry {
	uint8_t key[32], hash[32];
	uint32_t pos, len;
};
#define NOTE_SLOTS 31u
#define DRAFT_LIMIT 10u
#define LOCAL_LIMIT (NOTE_SLOTS-DRAFT_LIMIT)
struct note_label {
	uint8_t saved, pinned;
	char name[46];
};
struct directory {
	uint8_t hash[32];
	uint32_t version, seq;
	struct layer_entry pages[LAYER_MAX];
	struct note_label notes[NOTE_SLOTS];
	uint8_t paper[32]; // v3, stable template IDs by physical note slot
};
_Static_assert(sizeof(struct directory) <= 16384, "PDF directory");
static struct directory current_dir, temp_dir;
static uint8_t layer_bits[LAYER_RAW], packed_layer[2 * LAYER_RAW], layer_verify[2 * LAYER_RAW];
static int layer_bank = -1;
extern int annotation_io(uint32_t, void *, size_t, bool);
#include "document_page.inc"
static bool blank_layer(const void *p, size_t n)
{
	const uint8_t *b = p;
	while (n--) {
		if (*b++) {
			return false;
		}
	}
	return true;
}
static int directory_hash(struct directory *d, uint8_t hash[32])
{
	// V1 ends after the page array. Never interpret old bank padding as labels.
	size_t n = sizeof(*d);
	if (d->version < 3) n -= sizeof(d->paper);
	if (d->version == 1) n -= sizeof(d->notes);
	return digest(&d->version, n - 32, hash);
}
static int layer_init(void)
{
	if (layer_bank >= 0) {
		return 0;
	}
	bool dirty = false;
	int best = -1;
	for (int i = 0; i < 2; i++) {
		TRY(annotation_io(8192 + i * 16384, &temp_dir, sizeof(temp_dir), false));
		if (blank_layer(&temp_dir, sizeof(temp_dir))) {
			continue;
		}
		dirty = true;
		uint8_t check[32];
		TRY(directory_hash(&temp_dir, check));
		if (memcmp(check, temp_dir.hash, 32) || (temp_dir.version < 1 || temp_dir.version > 3)) {
			continue;
		}
		if (temp_dir.version < 3) memset(temp_dir.paper,0,sizeof(temp_dir.paper));
		if (temp_dir.version == 1) memset(temp_dir.notes,0,sizeof(temp_dir.notes));
		for (unsigned j = 0; j < LAYER_MAX; j++) {
			struct layer_entry *e = &temp_dir.pages[j];
			if (e->len && (e->len > sizeof(packed_layer) || e->pos < LAYER_START ||
				       page_offset(e) % 512 || page_offset(e) > LAYER_END - e->len)) {
				return -EBADMSG;
			}
		}
		if (best < 0 || temp_dir.seq > current_dir.seq) {
			current_dir = temp_dir;
			best = i;
		}
	}
	if (best < 0) {
		if (dirty) {
			return -EBADMSG;
		}
		memset(&current_dir, 0, sizeof(current_dir));
		current_dir.version = 1;
		best = 1;
	}
	layer_bank = best;
	return 0;
}
// A zero run or a literal run, each 1..128 bytes.
static size_t layer_pack(const uint8_t *bits, unsigned size)
{
	unsigned n = 0;
	for (unsigned i = 0; i < size;) {
		unsigned a = i;
		bool zero = bits[i] == 0;
		while (i < size && i - a < 128 && (bits[i] == 0) == zero) {
			i++;
		}
		packed_layer[n++] = (zero ? 128 : 0) | (i - a - 1);
		if (!zero) {
			memcpy(packed_layer + n, bits + a, i - a);
			n += i - a;
		}
	}
	return n;
}
static int bitmap_read(const uint8_t key[32], uint8_t *dst, unsigned size, bool restore, unsigned *length)
{
	TRY(layer_init());
	memset(dst, 0, size);
	for (int i = 0; i < LAYER_MAX; i++) {
		struct layer_entry *e = &current_dir.pages[i];
		if (!e->len || memcmp(e->key, key, 32)) {
			continue;
		}
		int len = page_read(e,size==LAYER_RAW ? DOC_PDF : DOC_NOTE,restore);
		TRY(len);
		if (length) *length=len;
		unsigned at = 0;
		for (unsigned j = 0; j < (unsigned)len;) {
			unsigned t = packed_layer[j++], n = (t & 127) + 1;
			if (n > size - at) {
				return -EBADMSG;
			}
			if (t < 128) {
				if (n > (unsigned)len - j) {
					return -EBADMSG;
				}
				memcpy(dst + at, packed_layer + j, n);
				j += n;
			}
			at += n;
		}
		return at == size || at*3 == size ? 0 : -EBADMSG;
	}
	return 0;
}
static int bitmap_load(const uint8_t key[32], uint8_t *dst, unsigned size)
{
	return bitmap_read(key,dst,size,false,NULL);
}
// Metadata and payload references become visible in the same bank switch.
static int directory_publish(void)
{
	temp_dir.version=3;
	if (!++temp_dir.seq) {
		return -EOVERFLOW;
	}
	TRY(directory_hash(&temp_dir, temp_dir.hash));
	int bank = 1 - layer_bank;
	layer_bank = -1;
	TRY(annotation_io(8192 + bank * 16384, &temp_dir, sizeof(temp_dir), true));
	TRY(annotation_io(8192 + bank * 16384, layer_verify, sizeof(temp_dir), false));
	if (memcmp(&temp_dir, layer_verify, sizeof(temp_dir))) {
		return -EIO;
	}
	layer_bank = bank;
	current_dir = temp_dir;
	return 0;
}

static int layer_put(const uint8_t key[32],const uint8_t *prior,unsigned len,
                     bool tagged, int copy_slot, const struct note_label *label, uint8_t paper)
{
 int k=-1;
 uint32_t pos=LAYER_START;
 for (int i = 0; i < LAYER_MAX; i++) {
		struct layer_entry *e = &current_dir.pages[i];
		if (e->len && (!memcmp(e->key, key, 32) || (prior && !memcmp(e->key,prior,32)))) {
			k = i;
			break;
		}
		if (!e->len && k < 0) {
			k = i;
		}
	}
	if (k < 0) {
		return -ENOSPC;
	}
	temp_dir = current_dir;
	if (label) { temp_dir.notes[copy_slot]=*label; temp_dir.paper[copy_slot]=paper; }
	struct layer_entry *next = &temp_dir.pages[k];
	if (len) {
		uint8_t hash[32];
		TRY(digest(packed_layer, len, hash));
		if (next->len && !memcmp(next->key,key,32) && !memcmp(next->hash, hash, 32)) {
			return 0;
		}
		// Never overwrite the currently committed copy, even on replacement.
		for (int i = 0; i < LAYER_MAX; i++) {
			struct layer_entry *e = &current_dir.pages[i];
			if (e->len && pos < page_offset(e) + e->len && pos + len > page_offset(e)) {
				pos = (page_offset(e) + e->len + 511) & ~511u;
				i = -1;
			}
		}
		if (pos > LAYER_END - len) {
			return -ENOSPC;
		}
		TRY(annotation_io(pos, packed_layer, len, true));
		TRY(annotation_io(pos, layer_verify, len, false));
		if (memcmp(packed_layer, layer_verify, len)) {
			return -EIO;
		}
		next->pos = pos | (unsigned)tagged;
		next->len = len;
		memcpy(next->key, key, 32);
		memcpy(next->hash, hash, 32);
	} else {
		if (!next->len) {
			return 0;
		}
		memset(next, 0, sizeof(*next));
	}
	return directory_publish();
}
// Commit a prepared payload. A format upgrade replaces its old key
// in the same directory transaction, keeping the previous bank readable.
static int layer_commit(const uint8_t key[32],const uint8_t *prior,unsigned len,unsigned size_hint)
{
 int sealed = page_seal(key,prior ? DOC_CANVAS : (size_hint == LAYER_RAW ? DOC_PDF : DOC_NOTE),len);
 TRY(sealed);
 len = sealed;
 return layer_put(key,prior,len,true,0,NULL,0);
}
static int bitmap_store(const uint8_t key[32], const uint8_t *bits, unsigned size)
{
	TRY(layer_init());
	
	
	if(size>3*400140u)return -E2BIG;
 unsigned original=size;
 if(blank_layer(bits+size/3,2*(size/3)))size/=3;
 // An existing note survives erasing its last mark. Only explicit Delete
 // releases it. A never-written sheet still consumes no slot.
 bool retain=false;
 if(original!=LAYER_RAW){
  for(unsigned i=0;i<LAYER_MAX;i++){
   const struct layer_entry *e=&current_dir.pages[i];
   if(e->len&&!memcmp(e->key,key,32)){retain=true;break;}
  }
 }
 unsigned len = !retain && blank_layer(bits, size) ? 0 : layer_pack(bits,size);
	return layer_commit(key,NULL,len,original);
}
#ifdef __ZEPHYR__
static K_MUTEX_DEFINE(bitmap_lock);
#define BITMAP_LOCK() k_mutex_lock(&bitmap_lock, K_FOREVER)
#define BITMAP_UNLOCK() k_mutex_unlock(&bitmap_lock)
#else
#define BITMAP_LOCK() ((void)0)
#define BITMAP_UNLOCK() ((void)0)
#endif
static int layer_load(const uint8_t key[32])
{
	BITMAP_LOCK();
	int rc = bitmap_load(key, layer_bits, LAYER_RAW);
	BITMAP_UNLOCK();
	return rc;
}
static int layer_store(const uint8_t key[32], const uint8_t *bits)
{
	BITMAP_LOCK();
	int rc = bitmap_store(key, bits, LAYER_RAW);
	BITMAP_UNLOCK();
	return rc;
}
#include "local_notes.inc"

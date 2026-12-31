#ifdef FERRARI_PDF_INK
#include "pdf_layers.inc"
static uint8_t page_key[32], book_hash[32], edit_bits[LAYER_RAW];
static int layer_status;
static bool editing;
static uint32_t layer_commits;
static void load_pdf_layer(void)
{
	layer_status = 0;
	if (view_error || !opened[0] || reader_kind() != BOOK_PDF || view_index >= db.n) {
		return;
	}
	uint8_t identity[100] = {0};
	memcpy(identity, db.docs[view_index].id, 64);
	memcpy(identity + 64, book_hash, 32);
	memcpy(identity + 96, &view_page, 4);
	layer_status = digest(identity, sizeof(identity), page_key);
	if (!layer_status) {
		layer_status = layer_load(page_key);
	}
	if (!layer_status) {
		layer_status = 1;
	}
}
static void compose_layer(uint8_t *dst)
{
	if (layer_status != 1) {
		return;
	}
	for (unsigned y = 0; y < VH; y++) {
		for (unsigned x = 0; x < VW; x++) {
			unsigned n = y * VW + x;
			unsigned mark=pigment_at(layer_bits,n,LAYER_PLANE);if(mark){
				dst[(180 + y) * 1620 + 90 + x] = ink_byte(mark);
			}
		}
	}
}
int pdf_status(void)
{
	return atomic_get(&rendering) ? 0 : layer_status;
}
#include "pdf_viewport.inc"
int pdf_begin(uint8_t *dst, uint8_t *base)
{
	if (pdf_status() != 1 || editing) {
		return -EAGAIN;
	}
	editing = true;
	scale_pct = 100;
	left_px = top_px = 0;
	memcpy(original_bits, layer_bits, LAYER_RAW);
	memset(base, 0, LAYER_PLANE);
	for (unsigned y = 0; y < VH; y++) {
		for (unsigned x = 0; x < VW; x++) {
			unsigned n = y * VW + x;
			if (view_pixels[n] >= 128) {
				base[n >> 3] |= 1u << (n & 7);
			}
			dst[(180 + y) * 1620 + 90 + x] = view_pixels[n];
		}
	}
	compose_layer(dst);
	for (unsigned i = 0; i < LAYER_RAW; i++) {
		projected_bits[i] = layer_bits[i];
	}
	return 0;
}
int pdf_finish(const uint8_t *dst)
{
	if (!editing) {
		return -EINVAL;
	}
	if (!dst) {
		editing = false;
		return 0;
	}
	capture_view(dst);
	if (memcmp(edit_bits, layer_bits, LAYER_RAW)) {
		TRY(layer_store(page_key, edit_bits));
		memcpy(layer_bits, edit_bits, LAYER_RAW);
		layer_commits++;
#ifdef FERRARI_READER
		remember_thumb();
#endif
	}
	editing = false;
	return 0;
}
#else
static void compose_layer(uint8_t *dst)
{
	(void)dst;
}
static void load_pdf_layer(void)
{
}
#endif

// Fixed-point viewport into the native PDF raster. Never resample a
// previously scaled page. Track changes relative to the projected layer.
static unsigned scale_pct, left_px, top_px;
static uint8_t original_bits[LAYER_RAW], projected_bits[LAYER_RAW];
static void capture_view(const uint8_t *dst)
{
	memcpy(edit_bits, original_bits, LAYER_RAW);
	for (unsigned y = 0; y < VH; y++) {
		unsigned row = (top_px + y * 100 / scale_pct) * VW;
		for (unsigned x = 0; x < VW; x++) {
			unsigned i = y * VW + x;
			unsigned id=ink_id(dst[(180+y)*1620+90+x]);
			if(id==pigment_at(projected_bits,i,LAYER_PLANE)) {
				continue;
			}
			unsigned n = row + left_px + x * 100 / scale_pct;
			if (view_pixels[n] >= 128) {
				continue;
			}
			paint_at(edit_bits,n,id);
		}
	}
}
int pdf_changed(const uint8_t *dst)
{
	if (!editing) {
		return -EINVAL;
	}
	capture_view(dst);
	return memcmp(edit_bits, layer_bits, LAYER_RAW) != 0;
}
void page_zoom(uint8_t *dst, uint8_t *base, unsigned scale, unsigned left, unsigned top)
{
	if (scale < 100 || scale > 400 || left + (VW - 1) * 100 / scale >= VW ||
	    top + (VH - 1) * 100 / scale >= VH || left >= VW || top >= VH) {
		return;
	}
	if (base) {
		if (!editing) {
			return;
		}
		capture_view(dst);
		memcpy(original_bits, edit_bits, LAYER_RAW);
		memset(base, 0, LAYER_PLANE);
		memset(projected_bits, 0, LAYER_RAW);
		scale_pct = scale;
		left_px = left;
		top_px = top;
	}
	const uint8_t *marks = base ? original_bits : layer_bits;
	for (unsigned y = 0; y < VH; y++) {
		unsigned row = (top + y * 100 / scale) * VW;
		for (unsigned x = 0; x < VW; x++) {
			unsigned n = row + left + x * 100 / scale, i = y * VW + x;
			uint8_t v = view_pixels[n];
			if (base && v >= 128) {
				base[i / 8] |= 1u << (i % 8);
			}
			unsigned id=layer_status==1?pigment_at(marks,n,LAYER_PLANE):0;
 if(id)v=ink_byte(id);
 dst[(180+y)*1620+90+x]=v;
 if(base&&id)paint_at(projected_bits,i,id);
		}
	}
}

// Local diagnostic only, before opening a book. No document IDs or document
// content enter this path. Use the reader's idle buffers for a synthetic page.
static int check_pdf_layer(int mode)
{
	static const char tag[] = "ZMarkable synthetic PDF layer test v1";
	TRY(digest(tag, sizeof(tag), page_key));
	memset(view_pixels, 0, sizeof(view_pixels));
	view_pixels[0] = 255;
	layer_bank = -1;
	TRY(layer_load(page_key));
	layer_status = 1;
	uint8_t *base = book_data + 1620 * 2160;
	TRY(pdf_begin(book_data, base));
	int rc = 0;
	if (base[0] != 1 || book_data[180 * 1620 + 90] != 255) {
		rc = -EIO;
	}
	if (mode == 2 && !blank_layer(layer_bits, LAYER_RAW)) {
		rc = -EEXIST;
	}
	for (unsigned y = 0; y < VH && !rc; y++) {
		for (unsigned x = 0; x < VW; x++) {
			unsigned n = y * VW + x;
			bool mark = y >= 200 && y < 1200 && x >= y && x < y + 9;
			uint8_t *pixel = book_data + (180 + y) * 1620 + 90 + x;
			if (mode == 2) {
				if (mark) {
					*pixel = 255;
				}
			} else if ((*pixel != 0) != (mark || n == 0)) {
				rc = -EBADMSG;
				break;
			}
		}
	}
	if (!rc && mode == 2) {
		rc = pdf_finish(book_data);
	} else if (!rc && mode == 4) {
		memset(book_data, 0, 1620 * 2160);
		rc = pdf_finish(book_data);
	}
	if (editing) {
		pdf_finish(NULL);
	}
	layer_status = 0;
	return rc;
}

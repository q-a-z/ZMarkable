#include "../app/src/draft.h"
#include <assert.h>
static uint8_t source[DRAFT_LEN], decoded[DRAFT_LEN], file[PBM_LEN];
int main(void)
{
	for (unsigned i = DRAFT_TOP * DRAFT_W / 8; i < DRAFT_LEN; i++) {
		source[i] = (i * 19 + 3) & 255;
	}
	pbm_write(file, source);
	assert(!pbm_load(decoded, file, PBM_LEN - 1));
	assert(pbm_load(decoded, file, PBM_LEN));
	assert(!memcmp(source, decoded, DRAFT_LEN));
	for (unsigned i = 0; i < DRAFT_H; i++) {
		assert(!(file[PBM_START + (i + 1) * PBM_STRIDE - 1] & 15));
	}
}

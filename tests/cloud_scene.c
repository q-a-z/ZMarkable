#include <stdio.h>
#include <assert.h>
#include "../app/src/rm_scene.h"
#include "../app/src/rm_preview.h"

static void empty_scenes(uint8_t *page, size_t n)
{
	uint8_t pixels[64*64];
	size_t end = 43;
	while (end+8 <= n && page[end+7] != 5)
		end += 8 + rm_word(page+end);
	assert(end+8 < n);
	memset(pixels, 255, sizeof(pixels));
	assert(!rm_preview(page, end, pixels, 64, 64));
	for (size_t i=0; i<sizeof(pixels); ++i) assert(!pixels[i]);
	assert(rm_preview(page, 43, pixels, 64, 64) < 0);
	assert(rm_preview(page, end-1, pixels, 64, 64) < 0);

	struct writer w = {.b=page,.cap=n,.len=end};
	size_t b = begin_block(&w,5,2,2);
	for(int i=1;i<=4;i++) id_tag(&w,i,0,i);
	byte(&w,0x54);
	word(&w,1);
	end_block(&w,b);
	assert(!w.fail && !rm_preview(page,w.len,pixels,64,64));
	page[end+7]=7;
	assert(rm_preview(page,w.len,pixels,64,64)<0);
	page[end+7]=5;
	page[end+6]=3;
	assert(rm_preview(page,w.len,pixels,64,64)<0);
}
int main(void)
{
	static uint8_t page[65536], author[16] = {1, 2, 3, 4};
	struct ink_sample ink[132];
	for (int i = 0; i < 132; i++) {
		ink[i] = (struct ink_sample){810 + i, 400 + i, 4, 128, 15, i != 1, 0, 0};
	}
	int n = scene_encode(page, sizeof(page), ink, 132, author);
	assert(n > 0 && scene_encode(page, 32, ink, 132, author) == -EFBIG);
	assert(scene_encode(page, sizeof(page), ink, 0, author) == -EINVAL);
	n = scene_encode(page, sizeof(page), ink, 132, author);
	FILE *f = fopen("build/desk/test-page.rm", "wb");
	assert(f && fwrite(page, 1, n, f) == (size_t)n);
	fclose(f);
	empty_scenes(page,n);
}

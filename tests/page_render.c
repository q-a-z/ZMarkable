#include <stdio.h>
#include <stdint.h>
#include <assert.h>
#include <string.h>
int render_book(const unsigned char *, int (*)(size_t,unsigned char *,size_t), size_t, int, int, int *, unsigned char *, int, int);
void close_book(void);
static unsigned char first[400 * 500], next[400 * 500];
static FILE *file;
static unsigned long highest;
static int failed;
static int chunk(size_t off, unsigned char *dst, size_t n)
{
	assert(n && n <= 32768);
	if (off+n>highest) highest=off+n;
	if (failed || fseek(file,off,SEEK_SET) || fread(dst,1,n,file)!=n) return -5;
	return 0;
}
static void check_jpx(void)
{
	unsigned char pdf[4096];
	FILE *f = fopen("build/desk/viewer-jpx.pdf", "rb");
	assert(f);
	size_t n = fread(pdf, 1, sizeof(pdf), f);
	assert(n && feof(f));
	fclose(f);
	int count = 0;
	assert(render_book(pdf, NULL, n, 0, 0, &count, first, 400, 500) == 0);
	assert(count == 1);
	for (int y = 50; y < 450; y += 50) {
		assert(first[y * 400 + 100] == 255);
		assert(first[y * 400 + 300] == 0);
	}
	close_book();
	puts("PDF JPXDecode pixels OK");
}
int main(void)
{
	check_jpx();
	for (int epub = 0; epub < 2; epub++) {
		file = fopen(
			epub ? "build/desk/viewer-test.epub" : "build/desk/viewer-test.pdf", "rb");
		assert(file);
		assert(!fseek(file,0,SEEK_END));
		size_t n = ftell(file);
		assert(n > (16u<<20));
		highest=0;
		int count = 0;
		assert(render_book(NULL, chunk, n, epub, 0, &count, first, 400, 500) == 0);
		assert(memchr(first,epub?243:245,sizeof(first)));
        assert(count == 2 && memchr(first, 255, sizeof(first)));
		assert(render_book(NULL, chunk, n, epub, 1, &count, next, 400, 500) == 0);
		assert(memcmp(first, next, sizeof(first)) && memchr(next, 255, sizeof(next)));
		assert(render_book(NULL, chunk, n, epub, 0, &count, next, 400, 500) == 0);
		assert(!memcmp(first, next, sizeof(first)));
		assert(highest > (16u<<20));
		close_book();
		failed=1;
		assert(render_book(NULL,chunk,n,epub,0,&count,first,400,500)==-5);
		failed=0;
		fclose(file);
		close_book();
		puts(epub ? "EPUB 1-2-1 OK" : "PDF 1-2-1 OK");
	}
}

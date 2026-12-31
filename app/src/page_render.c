// Memory and seekable local-object renderer. MuPDF is a separate AGPL dependency.
#include <errno.h>
#include <stdlib.h>
#include <math.h>
#include <mupdf/fitz.h>
extern fz_document_handler pdf_document_handler, epub_document_handler;
// RGB cube corners, indexed by R:G:B. The physical green and magenta
// patches read as olive and pink on this panel. Keep a fixed page-space
// screen so revisiting a page never changes the dither pattern.
unsigned char reader_pixel(int x,int y,const unsigned char *rgb)
{
 static const unsigned char levels[8]={255,243,242,244,245,241,246,0};
 static const unsigned char rank[16]={0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5};
 unsigned threshold=8+16*rank[(y&3)*4+(x&3)];
 int r=rgb[0],g=rgb[1],b=rgb[2];
 if(abs(r-g)+abs(g-b)<18)return (unsigned)((r+2*g+b)/4)>threshold?0:255;
 return levels[4*(r>threshold)+2*(g>threshold)+(b>threshold)];
}
static void silent(void *user, const char *msg)
{
	(void)user;
	(void)msg;
}
// Only zcloud uses these objects. Close before replacing the backing buffer.
static fz_context *ctx;
static fz_document *doc;
void close_book(void)
{
	if (ctx) {
		fz_drop_document(ctx, doc);
		fz_drop_context(ctx);
	}
	doc = NULL;
	ctx = NULL;
}
// zcloud owns a single document at a time. Never point MuPDF at the
// shared sync/index scratch buffer, which can change between page requests.
typedef int (*book_reader)(size_t offset, unsigned char *dst, size_t count);
static struct {
	book_reader read;
	int64_t length;
	int failed;
	unsigned char block[32768];
} source;

static int next_block(fz_context *ctx, fz_stream *in, size_t max)
{
	(void)max;
	if (in->pos >= source.length) return EOF;
	size_t n = source.length - in->pos;
	if (n > sizeof(source.block)) n = sizeof(source.block);
	int rc = source.read(in->pos, source.block, n);
	if (rc) {
		source.failed = rc;
		fz_throw(ctx, FZ_ERROR_SYSTEM, "local book read failed");
	}
	in->pos += n;
	in->rp = source.block;
	in->wp = in->rp + n;
	return *in->rp++;
}

static void seek_block(fz_context *ctx, fz_stream *in, int64_t delta, int whence)
{
	int64_t at = in->pos - (in->wp - in->rp);
	int64_t base = whence == SEEK_END ? source.length : whence == SEEK_CUR ? at : 0;
	if (delta < -base || delta > source.length - base)
		fz_throw(ctx, FZ_ERROR_FORMAT, "invalid local book offset");
	int64_t pos = base + delta;
	if (pos <= in->pos && pos >= in->pos - (in->wp - source.block)) {
		in->rp = in->wp - (in->pos - pos);
	} else {
		in->pos = pos;
		in->rp = in->wp = source.block;
	}
}

#include "book_probe.inc"
int render_book(const unsigned char *data, book_reader read, size_t len, int hint, int page, int *count,
		unsigned char *pixels, int width, int height)
{
	if (!len || (!read && !data) || !pixels || !count || page<0 || width<=0 || height<=0) return -EINVAL;
	if (!doc) {
		unsigned char head[4097]={0};
		size_t n=len<4096?len:4096;
		if (read) {int err=read(0,head,n);if(err)return err;}
		else memcpy(head,data,n);
		hint=signature(head,n,hint);
		if (!hint) return -ENOTSUP;
		if (hint==BOOK_MOBI) {
			// PalmDOC's encryption field precedes the optional MOBI header.
			if (n<86) return -EBADMSG;
			size_t off=((size_t)head[78]<<24)|(head[79]<<16)|(head[80]<<8)|head[81];
			if (off<86 || off>len-16) return -EBADMSG;
			unsigned char flags[2];
			if (read) {int err=read(off+12,flags,2);if(err)return err;}
			else memcpy(flags,data+off+12,2);
			if (flags[0] || flags[1]) return -EACCES;
		}
		if (hint==BOOK_DJVU) {
			active_kind=hint;
			return djvu_page(data,read,len,page,count,pixels,width,height);
		}
	}
	if (!ctx) {
		ctx = fz_new_context(NULL, NULL, 8 << 20);
	}
	if (!ctx) {
		return -ENOMEM;
	}
	fz_set_error_callback(ctx, silent, NULL);
	fz_set_warning_callback(ctx, silent, NULL);
	fz_stream *in = NULL;

	fz_page *p = NULL;
	fz_pixmap *pix = NULL;
	fz_device *dev = NULL;
	int rc = 0;
	fz_var(in);

	fz_var(p);
	fz_var(pix);
	fz_var(dev);
	fz_var(rc);
	fz_try(ctx)
	{
		if (!doc) {
			source.failed = 0;
			if (read) {
				source.read = read;
				source.length = len;
				in = fz_new_stream(ctx, &source, next_block, NULL);
				in->rp = in->wp = source.block;
				in->seek = seek_block;
			} else {
				in = fz_open_memory(ctx, data, len);
			}
			doc = open_format(in,hint);
			if (fz_needs_password(ctx, doc)) {
				rc = -EACCES;
				fz_throw(ctx, FZ_ERROR_FORMAT, "locked");
			}
			if (active_kind!=BOOK_PDF && active_kind!=BOOK_CBZ) {
				fz_layout_document(ctx, doc, 500, 630, 14);
			}
		}
		*count = fz_count_pages(ctx, doc);
		if (page < 0 || page >= *count) {
			fz_throw(ctx, FZ_ERROR_FORMAT, "page");
		}
		p = fz_load_page(ctx, doc, page);
		fz_rect r = fz_bound_page(ctx, p);
		float w = r.x1 - r.x0, h = r.y1 - r.y0;
		if (!(w > 0 && h > 0 && w < 1e7f && h < 1e7f)) {
			fz_throw(ctx, FZ_ERROR_FORMAT, "bounds");
		}
		float z = fminf(width / w, height / h);
		fz_matrix m = {z,
			       0,
			       0,
			       z,
			       (width - w * z) / 2 - r.x0 * z,
			       (height - h * z) / 2 - r.y0 * z};
		pix = fz_new_pixmap(ctx, fz_device_rgb(ctx),width,height,NULL,0);
        fz_clear_pixmap_with_value(ctx, pix, 255);
		dev = fz_new_draw_device(ctx, fz_identity, pix);
		fz_run_page(ctx, p, dev, m, NULL);
		fz_close_device(ctx, dev);
		for(int y=0;y<height;y++){
 const unsigned char *row=pix->samples+y*pix->stride;
 for(int x=0;x<width;x++)pixels[y*width+x]=reader_pixel(x,y,row+3*x);
		}
	}
	fz_always(ctx)
	{
		fz_drop_device(ctx, dev);
		fz_drop_pixmap(ctx, pix);
		fz_drop_page(ctx, p);
		fz_drop_stream(ctx, in);
	}
	fz_catch(ctx)
	{
		if (!rc) {
			rc = -EBADMSG;
		}
	}
	if (source.failed) rc = source.failed;
	if (rc) {
		close_book();
	}
	return rc;
}

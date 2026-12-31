#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "../app/src/thumbnail.h"
static uint8_t source[1440 * 1800], ink[3 * 1440 * 1800 / 8], out[THUMB_BYTES];
int main(void)
{
	for (int y=0; y<1800; ++y) memset(source+1440*y, 255, 720);
	reduce_page(out,source,NULL);
	for (int i=0; i<TW*TH; ++i) assert(out[i] == (i%TW < TW/2 ? 255 : 0));
	for (int y=1788; y<1800; ++y)
		for (int x=1428; x<1440; ++x) ink[(y*1440+x)/8] |= 1u<<(x%8);
	reduce_page(out,source,ink);
	assert(out[TW*TH-1]==255 && !out[TW*TH-2] && !out[TW*TH-TW-1]);
	memset(source,243,sizeof(source));reduce_page(out,source,ink);assert(out[0]==243 && out[TW*TH-1]==255);// A red 5/16 highlight on paper and a 1:1 split of blue and red.
	for (int mode=0;mode<2;mode++) {
		for (unsigned i=0;i<sizeof(source);i++) {
			unsigned x=i%1440,y=i/1440;
			source[i]=mode ? (x%2 ? 243:245) :
				(((!(x&1)&&!(y&1)) || ((x&3)==1&&(y&3)==1))?245:0);
		}
		reduce_page(out,source,NULL);
		for (int small=0;small<2;small++) {
			int count=0, size=small?2000:18000;
			for (int i=0;i<size;i++) {
				uint8_t v=out[i+(small?18000:0)];
				assert(v==245 || v==(mode?243:0));
				count+=v==245;
			}
			assert(count*1000/size >= (mode?490:302));
			assert(count*1000/size <= (mode?510:323));
		}
	}
	memset(source,243,sizeof(source));
	memset(ink,0,sizeof(ink));
	memset(ink+sizeof(ink)/3,255,2*sizeof(ink)/3);
	reduce_page(out,source,ink);
	for(unsigned i=0;i<sizeof(out);i++)assert(out[i]==245);
	puts("thumbnail OK");
}

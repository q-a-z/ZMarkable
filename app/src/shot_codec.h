#pragma once
#include <stddef.h>
#include <stdint.h>
#include <errno.h>
#define SHOT_PIXELS (1620u * 2160u)
// Each packet is 1..128 literal pixels or a run of 3..128 identical pixels.
// Palette bytes (including 241..246) and anti-alias coverage are lossless.
static int pack_shot(const uint8_t *src, size_t n,
                     int (*emit)(const uint8_t *,size_t))
{
	while (n) {
		size_t len=1;
		while (len<n && len<128 && src[len]==src[0]) len++;
		uint8_t code;
		if (len>=3) {
			code=128+(len-1);
			int rc=emit(&code,1);
			if (rc) return rc;
			rc=emit(src,1);
			if (rc) return rc;
		} else {
			while (len<n && len<128) {
				if (len+2<n && src[len]==src[len+1] && src[len]==src[len+2]) break;
				len++;
			}
			code=len-1;
			int rc=emit(&code,1);
			if (rc) return rc;
			rc=emit(src,len);
			if (rc) return rc;
		}
		src+=len;
		n-=len;
	}
	return 0;
}

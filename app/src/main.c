/*
 * Glue between Zephyr and the Rust part of the image.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"

#include <stddef.h>
#include <stdint.h>

#include <zephyr/kernel.h>
#include <zephyr/sys/device_mmio.h>
#include <zephyr/sys/poweroff.h>

#if !defined(FERRARI_LIBRARY_MAP) || !defined(FERRARI_CONTENT)
int ferrari_screenshot(const uint8_t *src, unsigned wide)
{
	return -ENOTSUP;
}
#endif

#ifndef FERRARI_SETTINGS
int launcher_policy(void){return 0;}
int launcher_switch(void){return -ENOTSUP;}
#endif

int main(void)
{
	rust_main();
	return 0;
}

/* Zephyr calls for the Rust part.  Kept here so that the Rust side only sees
 * plain integers instead of Zephyr types.
 */

int64_t ferrari_uptime_ms(void)
{
	return k_uptime_get();
}

void ferrari_sleep_ms(int32_t ms)
{
	(void)k_sleep(K_MSEC(ms));
}

void ferrari_busy_wait_ms(int32_t ms)
{
	uint64_t frequency;
	uint64_t now;
	uint64_t end;

	__asm__ volatile("mrs %0, cntfrq_el0" : "=r"(frequency));
	__asm__ volatile("mrs %0, cntvct_el0" : "=r"(now));
	end = now + (uint64_t)ms * frequency / 1000;

	do {
		__asm__ volatile("mrs %0, cntvct_el0" : "=r"(now));
	} while (now < end);
}

uintptr_t ferrari_map_device(uintptr_t phys_addr, size_t size)
{
	mm_reg_t addr;

	/* The mapping of the kernel does not fail: it takes the memory it
	 * needs or stops the image. */
	device_map(&addr, phys_addr, size, K_MEM_CACHE_NONE);
	return (uintptr_t)addr;
}

void ferrari_watchdog_kick(void)
{
	/* WDOG1, which the boot loader arms: the service register takes the
	 * two magic halves, one after the other. */
	static uintptr_t wdog;
	uintptr_t base = wdog;

	if (base == 0) {
		base = ferrari_map_device(0x30280000u, 0x1000);
		wdog = base;
	}
	*(volatile uint16_t *)(base + 0x02) = 0x5555;
	*(volatile uint16_t *)(base + 0x02) = 0xaaaa;
}

void ferrari_poweroff(void)
{
	sys_poweroff();
}

void ferrari_reset(void)
{
	register unsigned long function_id __asm__("x0") = 0x84000009UL;

	/* PSCI SYSTEM_RESET, the SMC32 calling convention. */
	__asm__ volatile("smc #0"
			 : "+r"(function_id)
			 :
			 : "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11",
			   "x12", "x13", "x14", "x15", "x16", "x17", "memory");

	for (;;) {
	}
}

int32_t ferrari_auto_return_ms(void)
{
#ifdef FERRARI_AUTO_RETURN_MS
	return FERRARI_AUTO_RETURN_MS;
#else
	return 0;
#endif
}

/* Whether the shell of the console is the only one to drive the display
 * in this build: the main thread then leaves it alone, so that a command
 * and the boot sequence never meet on the same lines. */
int ferrari_shell_image(void)
{
#ifdef FERRARI_SHELL_IMAGE
	return 1;
#else
	return 0;
#endif
}
#ifndef FERRARI_CLOUD
void cloud_point(int x, int y, int width, int pressure, int tool, int start, int tone)
{
}
void cloud_history(int mode)
{
}
int sync_set(int k,int v,const char *s,int n){return -1;}
void sync_state(int *p,char *s,int idx){}
int sync_export(int i,unsigned rev){return -1;}
int cloud_note(void)
{
	return -1;
}
void cloud_progress(int32_t *p)
{
	p[0] = p[1] = 0;
}
int cloud_batch(int a,uint32_t d,const uint8_t *mask){return -1;}
int cloud_file(uint32_t i,int a,uint32_t d,const char *n,uint32_t l){return -1;}
int workspace_load(uint8_t *dst, size_t n) { return -ENOTSUP; }
int workspace_save(const uint8_t *src, size_t n) { return -ENOTSUP; }
int workspace_id(uint32_t i, uint8_t *dst) { return 0; }
void cloud_details(uint32_t i,uint32_t *out){}
uint32_t cloud_kind(uint32_t i)
{
	return 0;
}
int cloud_row(uint32_t i, char *s)
{
	return -1;
}
int cloud_edit(uint32_t i, int op)
{
	return -1;
}
void cloud_info(int32_t *p)
{
	p[0] = -3;
}
int cloud_start(const uint8_t *p, int n)
{
	return -1;
}
#endif

#ifndef FERRARI_READER
int cloud_thumbnail(uint32_t idx,uint32_t page,uint8_t *dst){return 0;}
int cloud_open_page(uint32_t idx,uint32_t page){return -ENOTSUP;}
int cloud_paint_page(uint32_t idx,uint32_t page,uint8_t *pixels){return -ENOTSUP;}
#endif

#ifndef FERRARI_PDF_INK
int notes_preview(unsigned slot,uint8_t *dst){return -ENOTSUP;}
int notes_paper(unsigned slot,int value){return -ENOTSUP;}
int notes_camera(void *out){return -ENOTSUP;}
int notes_move(unsigned slot,uint8_t *dst,void *view,int fx,int fy,int tx,int ty,int ratio){return -ENOTSUP;}
int notes_open(unsigned slot,uint8_t *dst){return -ENOTSUP;}
int notes_catalog(void *out){return -ENOTSUP;}
int notes_action(unsigned slot,unsigned rev,unsigned op,const char *name,unsigned len){return -ENOTSUP;}
int notes_queue(unsigned slot,const uint8_t *src,bool flush){return -ENOTSUP;}
int pdf_status(void){return 0;}
int pdf_begin(uint8_t *dst,uint8_t *base){return -ENOTSUP;}
int pdf_finish(const uint8_t *dst){return -ENOTSUP;}
#endif

#ifndef FERRARI_PDF_INK
void page_zoom(uint8_t *dst,uint8_t *base,unsigned scale,unsigned left,unsigned top){}
int pdf_changed(const uint8_t *dst){return -ENOTSUP;}
#endif

#ifndef FERRARI_CONTENT
int content_write(unsigned b,const uint8_t *src,unsigned n,bool head){return -ENOTSUP;}
unsigned package_receive(const uint8_t **data){return 0;}
void package_result(int rc){}
int content_read(unsigned bank,uint8_t *dst,unsigned bytes){return -ENOTSUP;}
#endif

#ifndef FERRARI_READER
int web_control(int action,char *out){return -1;}
int mirror_poll(const unsigned char *p,int b,int *o){return 0;}
int mirror_pending(void){return 0;}
int mirror_watching(void){return 0;}
#endif

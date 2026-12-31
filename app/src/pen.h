#pragma once
#include <zephyr/kernel.h>

extern struct k_mutex ferrari_gpio5_bus;
bool ferrari_pen_active(void);
void ferrari_pen_dsi_status(int stable, int lanes);
int ferrari_pen_start(void);
void ferrari_pen_stop(void);
void ferrari_pen_prepare(const uint32_t *frame);
int ferrari_pen_pan(const uint32_t *frame);
#ifdef FERRARI_DIAG
struct shell;
void ferrari_pen_status(const struct shell *sh);
void ferrari_pen_taps(const struct shell *sh);
#endif

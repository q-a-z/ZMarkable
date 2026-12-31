#include "ferrari.h"
#include <zephyr/drivers/clock_control.h>
static inline void wr(uint32_t value, uintptr_t reg)
{
	*(volatile uint32_t *)reg = value;
}
static inline uint32_t rd(uintptr_t reg)
{
	return *(volatile uint32_t *)reg;
}
/* The generic CCM driver assumes RT PFD0 for USDHC2. Ferrari instead
 * uses SYS_PLL1_400M, no divider. Only touch the wireless controller. */
static int init_radio_clock(const struct device *dev)
{
	uintptr_t ccm = (uintptr_t)CCM_BASE;
	wr(3, ccm + 0x4528); /* clear CCGR */
	wr(BIT(28) | BIT(24), ccm + 0xac80);
	wr(3, ccm + 0x4524); /* set CCGR */
	return (rd(ccm + 0xac80) & 0x1707003fu) == (BIT(28) | BIT(24)) ? 0 : -EIO;
}
static int rate(const struct device *dev, clock_control_subsys_t sub, uint32_t *hz)
{
	*hz = 400000000;
	return 0;
}
static DEVICE_API(clock_control, radio_clock_api) = {.get_rate = rate};
DEVICE_DT_DEFINE(DT_NODELABEL(radio_clk), init_radio_clock, NULL, NULL, NULL, PRE_KERNEL_2, 45,
		 &radio_clock_api);

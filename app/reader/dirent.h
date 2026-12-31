// Memory streams only. No directory backend on Zephyr.
#pragma once
#include <errno.h>
typedef struct {int unused;} DIR;
struct dirent {char d_name[1];};
static inline DIR *opendir(const char *p){(void)p;errno=ENOSYS;return NULL;}
static inline struct dirent *readdir(DIR *p){(void)p;errno=ENOSYS;return NULL;}
static inline int closedir(DIR *p){(void)p;errno=ENOSYS;return -1;}

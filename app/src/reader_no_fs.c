// The reader supports memory streams only. Picolibc stdio references these
// unavailable POSIX operations even when no path is opened.
#include <errno.h>
#include <unistd.h>
#include <fcntl.h>
#define NO_FILES                                                                                   \
	do {                                                                                       \
		errno = ENOSYS;                                                                    \
		return -1;                                                                         \
	} while (0)
int open(const char *p, int flags, ...)
{
	NO_FILES;
}
int close(int fd)
{
	NO_FILES;
}
int unlink(const char *p)
{
	NO_FILES;
}
int ftruncate(int fd, off_t size)
{
	NO_FILES;
}
off_t lseek(int fd, off_t off, int whence)
{
	NO_FILES;
}
ssize_t read(int fd, void *dst, size_t n)
{
	NO_FILES;
}
ssize_t write(int fd, const void *src, size_t n)
{
	NO_FILES;
}

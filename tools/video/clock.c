/* Moves the wall clock of the server by VIDEO_CLOCK seconds, so that the video always
   has the same day. The server itself knows nothing of it. */

#include <stdlib.h>
#include <time.h>

static time_t offset(void) {
  const char *seconds = getenv("VIDEO_CLOCK");
  return seconds ? (time_t)atoll(seconds) : 0;
}

#ifdef __APPLE__
static int moved(clockid_t clock, struct timespec *now) {
  int result = clock_gettime(clock, now);
  if (result == 0 && clock == CLOCK_REALTIME) now->tv_sec += offset();
  return result;
}
__attribute__((used, section("__DATA,__interpose"))) static struct {
  const void *ours, *theirs;
} replaced = {(const void *)moved, (const void *)clock_gettime};
#else
#include <sys/syscall.h>
#include <unistd.h>
int clock_gettime(clockid_t clock, struct timespec *now) {
  int result = (int)syscall(SYS_clock_gettime, clock, now);
  if (result == 0 && clock == CLOCK_REALTIME) now->tv_sec += offset();
  return result;
}
#endif

// Used only by tests/xorg.sh in a private filesystem and network namespace.
#include <X11/extensions/XI2.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include <xf86-input-inputtest-protocol.h>

#define SEND(fd, event)                                                        \
  assert(send(fd, &(event), sizeof(event), 0) == sizeof(event))
#define RECEIVE(fd, event)                                                     \
  assert(recv(fd, &(event), sizeof(event), MSG_WAITALL) == sizeof(event))

static int device(const char *path) {
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  snprintf(addr.sun_path, sizeof addr.sun_path, "%s", path);
  int fd = socket(AF_UNIX, SOCK_STREAM, 0);
  assert(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
  xf86ITEventClientVersion version = {
      {sizeof version, XF86IT_EVENT_CLIENT_VERSION}, 1, 1};
  SEND(fd, version);
  xf86ITResponseServerVersion reply;
  RECEIVE(fd, reply);
  assert(reply.header.type == XF86IT_RESPONSE_SERVER_VERSION &&
         reply.major == 1);
  return fd;
}

static void sync_events(int fd) {
  xf86ITEventWaitForSync sync = {{sizeof sync, XF86IT_EVENT_WAIT_FOR_SYNC}};
  SEND(fd, sync);
  xf86ITResponseSyncFinished reply;
  RECEIVE(fd, reply);
  assert(reply.header.type == XF86IT_RESPONSE_SYNC_FINISHED);
}

int main(int argc, char **argv) {
  assert(argc == 5 && access("/tmp/isolated-overlay-test", F_OK) == 0);
  int touch = device("/tmp/touch"), pen = device("/tmp/stylus");
  for (int i = 1; i < argc; i += 2) {
    xf86ITValuatorData axes = {
        .mask = {0x13},
        .valuators = {(atoi(argv[i]) + 0.5) * 65536 / 960,
                      (atoi(argv[i + 1]) + 0.5) * 65536 / 540, 0, 0, 650}};
    xf86ITEventTouch tap = {
        {sizeof tap, XF86IT_EVENT_TOUCH}, i, XI_TouchBegin, axes};
    SEND(touch, tap);
    tap.touch_type = XI_TouchEnd;
    SEND(touch, tap);
    sync_events(touch);
    xf86ITEventProximity prox = {
        {sizeof prox, XF86IT_EVENT_PROXIMITY}, 1, axes};
    SEND(pen, prox);
    xf86ITEventMotion move = {{sizeof move, XF86IT_EVENT_MOTION}, 1, axes};
    SEND(pen, move);
    xf86ITEventButton stroke = {
        {sizeof stroke, XF86IT_EVENT_BUTTON}, 1, 1, 1, axes};
    SEND(pen, stroke);
    stroke.is_press = 0;
    SEND(pen, stroke);
    prox.is_prox_in = 0;
    SEND(pen, prox);
    sync_events(pen);
  }
  close(pen);
  close(touch);
  return 0;
}

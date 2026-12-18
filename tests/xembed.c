// Minimal X11 tray owner on the isolated Xvfb display. Verify the docking
// request.
#include <X11/Xlib.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(void) {
  const char *runtime = getenv("XDG_RUNTIME_DIR");
  if (!runtime || chdir(runtime) != 0 ||
      access("isolated-overlay-test", F_OK) != 0)
    return 1;
  Display *d = XOpenDisplay(NULL);
  if (!d)
    return 1;
  Atom selection = XInternAtom(d, "_NET_SYSTEM_TRAY_S0", False);
  Atom opcode = XInternAtom(d, "_NET_SYSTEM_TRAY_OPCODE", False);
  if (XGetSelectionOwner(d, selection) != None)
    return 2;
  Window host =
      XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 32, 32, 0, 0, 0);
  XSetSelectionOwner(d, selection, host, CurrentTime);
  XMapWindow(d, host);
  if (XGetSelectionOwner(d, selection) != host)
    return 3;
  puts("ready");
  fflush(stdout);
  alarm(12);
  XEvent event;
  while (XNextEvent(d, &event) == 0) {
    if (event.type != ClientMessage || event.xclient.message_type != opcode ||
        event.xclient.format != 32 || event.xclient.data.l[1] != 0)
      continue;
    Window item = event.xclient.data.l[2];
    XReparentWindow(d, item, host, 0, 0);
    XResizeWindow(d, item, 32, 32);
    XMapWindow(d, item);
    XSync(d, False);
    XWindowAttributes attrs;
    if (!XGetWindowAttributes(d, item, &attrs) || attrs.map_state != IsViewable)
      return 4;
    puts("docked");
    fflush(stdout);
    getchar();
    break;
  }
  XCloseDisplay(d);
  return 0;
}

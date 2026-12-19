// Inspect only the composited test window on a private X server.
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/shape.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(void) {
  char marker[4096];
  if (!getenv("XDG_RUNTIME_DIR"))
    return 1;
  snprintf(marker, sizeof marker, "%s/isolated-overlay-test",
           getenv("XDG_RUNTIME_DIR"));
  if (access(marker, F_OK) != 0)
    return 1;
  Display *d = XOpenDisplay(NULL);
  if (!d)
    return 1;
  Window root = DefaultRootWindow(d), parent, *children;
  unsigned count;
  if (!XQueryTree(d, root, &root, &parent, &children, &count))
    return 2;
  int found = 0;
  for (unsigned i = 0; i < count; i++) {
    XWindowAttributes a;
    if (!XGetWindowAttributes(d, children[i], &a) ||
        a.map_state != IsViewable || !a.override_redirect || a.depth != 32 ||
        a.width < 400 || a.height < 20)
      continue;
    int n = -1, order;
    XRectangle *rects =
        XShapeGetRectangles(d, children[i], ShapeInput, &n, &order);
    if (rects)
      XFree(rects);
    if (n != 0) {
      fprintf(stderr, "Nonempty input shape %d\n", n);
      return 3;
    }
    XImage *im =
        XGetImage(d, children[i], 0, 0, a.width, a.height, AllPlanes, ZPixmap);
    if (!im)
      return 4;
    if (XGetPixel(im, 2, 2) != 0)
      return 5;
    int ink = 0;
    for (int y = 1; y < a.height - 1 && !ink; y++) {
      for (int x = 1; x < a.width - 1; x++) {
        if (XGetPixel(im, x, y) == 0xffffffffUL) {
          printf("%d %d %d %d\n", a.x + x, a.y + y, a.x + 2, a.y + 2);
          ink = 1;
          found++;
          break;
        }
      }
    }
    XDestroyImage(im);
  }
  XFree(children);
  XCloseDisplay(d);
  return found == 1 ? 0 : 6;
}

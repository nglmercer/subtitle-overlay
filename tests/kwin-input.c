#include "fake.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>
struct org_kde_kwin_fake_input *input;
static void global(void *data, struct wl_registry *reg, uint32_t id,
                   const char *iface, uint32_t version) {
  if (!strcmp(iface, org_kde_kwin_fake_input_interface.name) && version >= 5)
    input = wl_registry_bind(reg, id, &org_kde_kwin_fake_input_interface, 5);
}
static void remove_global(void *data, struct wl_registry *reg, uint32_t id) {}
int main(int argc, char **argv) {
  char marker[4096];
  if (!getenv("XDG_RUNTIME_DIR") || !getenv("WAYLAND_DISPLAY") ||
      strcmp(getenv("WAYLAND_DISPLAY"), "wayland-2"))
    return 1;
  snprintf(marker, sizeof marker, "%s/isolated-overlay-test",
           getenv("XDG_RUNTIME_DIR"));
  if (access(marker, F_OK) != 0 || getenv("WAYLAND_SOCKET"))
    return 1;
  struct wl_display *disp = wl_display_connect("wayland-2");
  if (!disp)
    return 1;
  struct wl_registry *reg = wl_display_get_registry(disp);
  struct wl_registry_listener listener = {global, remove_global};
  wl_registry_add_listener(reg, &listener, NULL);
  wl_display_roundtrip(disp);
  if (!input)
    return 2;
  org_kde_kwin_fake_input_authenticate(input, "Overlay test",
                                       "Isolated KWin input delivery");
  wl_display_roundtrip(disp);
  // Allow the GTK client to bind the new virtual seat devices.
  usleep(300000);
  if (argc != 1 && argc != 5)
    return 3;
  for (int i = 1; i == 1 || i < argc; i += 2) {
    int x = wl_fixed_from_int(argc == 1 ? 482 : atoi(argv[i])),
        y = wl_fixed_from_int(argc == 1 ? 452 : atoi(argv[i + 1]));
    org_kde_kwin_fake_input_pointer_motion_absolute(input, x, y);
    wl_display_roundtrip(disp);
    usleep(100000);
    org_kde_kwin_fake_input_button(input, 272, 1);
    org_kde_kwin_fake_input_pointer_motion_absolute(input, x + 2560, y);
    org_kde_kwin_fake_input_button(input, 272, 0);
    org_kde_kwin_fake_input_axis(input, 0, wl_fixed_from_int(10));
    org_kde_kwin_fake_input_keyboard_key(input, 30, 1);
    org_kde_kwin_fake_input_keyboard_key(input, 30, 0);
    wl_display_roundtrip(disp);
    usleep(100000);
    org_kde_kwin_fake_input_touch_down(input, 1, x, y);
    org_kde_kwin_fake_input_touch_frame(input);
    org_kde_kwin_fake_input_touch_motion(input, 1, x + 2560, y);
    org_kde_kwin_fake_input_touch_frame(input);
    org_kde_kwin_fake_input_touch_up(input, 1);
    org_kde_kwin_fake_input_touch_frame(input);
    wl_display_roundtrip(disp);
    usleep(100000);
  }
  org_kde_kwin_fake_input_destroy(input);
  wl_display_disconnect(disp);
}

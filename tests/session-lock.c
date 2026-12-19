// Exercise only the private compositor socket supplied by tests/lock.py.
// No display discovery, authentication or host session interaction.
#include "session-lock.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wayland-client.h>
static struct ext_session_lock_manager_v1 *manager;
static int state;
static void global(void *data, struct wl_registry *r, uint32_t id,
                   const char *iface, uint32_t version) {
  if (!strcmp(iface, ext_session_lock_manager_v1_interface.name))
    manager =
        wl_registry_bind(r, id, &ext_session_lock_manager_v1_interface, 1);
}
static void removed(void *data, struct wl_registry *r, uint32_t id) {}
static void locked(void *data, struct ext_session_lock_v1 *lock) { state = 1; }
static void finished(void *data, struct ext_session_lock_v1 *lock) {
  state = -1;
}
int main(int argc, char **argv) {
  if (argc != 2 || atoi(argv[1]) < 3)
    return 1;
  struct wl_display *d = wl_display_connect_to_fd(atoi(argv[1]));
  if (!d)
    return 2;
  struct wl_registry *r = wl_display_get_registry(d);
  struct wl_registry_listener registry = {global, removed};
  wl_registry_add_listener(r, &registry, NULL);
  if (wl_display_roundtrip(d) < 0 || !manager)
    return 3;
  struct ext_session_lock_v1 *lock = ext_session_lock_manager_v1_lock(manager);
  struct ext_session_lock_v1_listener listener = {locked, finished};
  ext_session_lock_v1_add_listener(lock, &listener, NULL);
  while (!state && wl_display_dispatch(d) >= 0) {
  }
  if (state != 1)
    return 4;
  puts("locked");
  fflush(stdout);
  getchar();
  ext_session_lock_v1_unlock_and_destroy(lock);
  if (wl_display_roundtrip(d) < 0)
    return 5;
  wl_display_disconnect(d);
  return 0;
}

#include "subtitle_overlay.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(void) {
    SoConfig config = {sizeof config, SO_ABI_VERSION, 0};
    SubtitleOverlay *overlay = NULL;
    char buffer[4096];
    if (so_create(&config, &overlay)) {
        so_last_error(buffer, sizeof buffer);
        fprintf(stderr, "%s\n", buffer);
        return 1;
    }
    assert(so_capabilities(overlay, buffer, sizeof buffer) == 0);
    puts(buffer);
    assert(so_upsert(overlay, "\xff", 1) < 0);
    const char *caption = "{\"id\":\"a\",\"text\":\"Hello from C\"}";
    assert(so_upsert(overlay, caption, strlen(caption)) == 0);
    sleep(2);
    assert(so_clear(overlay) == 0);
    assert(so_close(overlay) == 0);
    assert(so_close(overlay) == 0);
    so_free(overlay);
    return 0;
}

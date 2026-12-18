#ifndef SUBTITLE_OVERLAY_H
#define SUBTITLE_OVERLAY_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct SubtitleOverlay SubtitleOverlay;
#define SO_ABI_VERSION 1
typedef struct {
    uint32_t size;
    uint32_t version;
    uint32_t backend; /* 0 auto, 1 X11, 2 Wayland, 3 GNOME */
} SoConfig;
/* Serialize calls per handle. Pass valid, non-null pointers to readable UTF-8
   bytes, without a trailing NUL. Strings are copied on submission.
   0 success, 1 no event, -1 error, -2 panic, -3 output too small. */
int32_t so_create(const SoConfig *, SubtitleOverlay **);
int32_t so_upsert(SubtitleOverlay *, const char *caption_json, size_t);
int32_t so_remove(SubtitleOverlay *, const char *id, size_t);
int32_t so_set_style(SubtitleOverlay *, const char *style_json, size_t);
int32_t so_set_target(SubtitleOverlay *, const char *target_json, size_t);
int32_t so_clear(SubtitleOverlay *);
int32_t so_hide(SubtitleOverlay *);
int32_t so_show(SubtitleOverlay *);
int32_t so_close(SubtitleOverlay *);
/* Writable buffers include space for a terminating NUL. Errors are thread-local. */
int32_t so_last_error(char *, size_t);
int32_t so_capabilities(SubtitleOverlay *, char *, size_t);
int32_t so_poll_event(SubtitleOverlay *, char *, size_t);
/* Release once, even after close. NULL is accepted. */
void so_free(SubtitleOverlay *);
#ifdef __cplusplus
}
#endif
#endif

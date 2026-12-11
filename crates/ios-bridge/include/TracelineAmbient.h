#ifndef TRACELINE_AMBIENT_H
#define TRACELINE_AMBIENT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct TAPlayer TAPlayer;

// Prepare from a UTF-8 file path, resolving shared notation beside the score.
// Returns NULL on invalid input. The path only needs to outlive this call.
// Starts paused.
TAPlayer *ta_player_open(const char *path, uint32_t rate, uint64_t seed,
                         uint32_t fade_frames);

// Pass a live handle to every control call. One control thread may publish
// commands and read snapshots during render.
void ta_player_set_running(TAPlayer *player, bool running);
uint64_t ta_player_frames(const TAPlayer *player);
bool ta_player_is_quiet(const TAPlayer *player);

// Pass a live handle to one callback at a time. Both planes must be aligned,
// writable and disjoint, with space for capacity floats. A null handle, null
// plane, or frame count above capacity returns false without writing.
bool ta_player_render(TAPlayer *player, float *left, float *right,
                      uint32_t frames, uint32_t capacity);

// Accepts NULL. For a live handle, the caller must exclude all in-flight and
// future calls before destroy; this function frees the handle immediately.
void ta_player_destroy(TAPlayer *player);

#endif

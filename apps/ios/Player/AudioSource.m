#import "AudioSource.h"
#include <stdatomic.h>
#include <string.h>
#include <time.h>

enum { Busy = 1, Retired = 2 };
_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "Render entry must be lock-free");

@interface TARenderGate : NSObject {
@public
    atomic_uint entry;
}
@end

@implementation TARenderGate
@end

@implementation TAAudioSource {
    TARenderGate *_gate;
}

- (instancetype)initWithPlayer:(TAPlayer *)player format:(AVAudioFormat *)format {
    self = [super init];
    if (!self) return nil;

    TARenderGate *gate = [TARenderGate new];
    atomic_init(&gate->entry, 0);
    _gate = gate;
    _node = [[AVAudioSourceNode alloc] initWithFormat:format
                                        renderBlock:^OSStatus(BOOL *silence,
                                                              const AudioTimeStamp *timestamp,
                                                              AVAudioFrameCount frames,
                                                              AudioBufferList *output) {
        if (output->mNumberBuffers != 2) return kAudio_ParamError;
        AudioBuffer left = output->mBuffers[0];
        AudioBuffer right = output->mBuffers[1];
        uint32_t capacity = MIN(left.mDataByteSize, right.mDataByteSize) / sizeof(float);
        if (left.mNumberChannels != 1 || right.mNumberChannels != 1 ||
            !left.mData || !right.mData || frames > capacity) return kAudio_ParamError;

        // The block keeps the gate, not the player, alive. A late invocation
        // after retirement sees silence and never uses the captured pointer.
        unsigned expected = 0;
        if (!atomic_compare_exchange_strong_explicit(&gate->entry, &expected, Busy,
                                                      memory_order_acquire,
                                                      memory_order_relaxed)) {
            memset(left.mData, 0, (size_t)frames * sizeof(float));
            memset(right.mData, 0, (size_t)frames * sizeof(float));
            *silence = YES;
            return noErr;
        }
        bool rendered = ta_player_render(player, left.mData, right.mData, frames, capacity);
        atomic_fetch_and_explicit(&gate->entry, ~Busy, memory_order_release);
        *silence = NO;
        return rendered ? noErr : kAudio_ParamError;
    }];
    return self;
}

- (void)retire {
    atomic_fetch_or_explicit(&_gate->entry, Retired, memory_order_acq_rel);
    while (atomic_load_explicit(&_gate->entry, memory_order_acquire) & Busy) {
        nanosleep(&(struct timespec){ .tv_nsec = 100000 }, NULL);
    }
}

@end

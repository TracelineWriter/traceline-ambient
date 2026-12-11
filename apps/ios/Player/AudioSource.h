#import <AVFAudio/AVFAudio.h>
@import TracelineAmbientBridge;

NS_ASSUME_NONNULL_BEGIN

@interface TAAudioSource : NSObject
@property(nonatomic, readonly) AVAudioSourceNode *node;
- (instancetype)initWithPlayer:(TAPlayer *)player format:(AVAudioFormat *)format;
// Call on the control thread before releasing the player or handing it to a new source.
- (void)retire;
- (instancetype)init NS_UNAVAILABLE;
@end

NS_ASSUME_NONNULL_END

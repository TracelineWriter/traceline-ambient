#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>
#include <stdbool.h>

typedef void (*TracelineQuitRequest)(void);
typedef bool (*TracelineNotesSafe)(void);

@interface TracelineQuitDelegate : NSObject <NSApplicationDelegate>
@property(nonatomic, strong) id<NSApplicationDelegate> original;
@property(nonatomic, assign) TracelineQuitRequest requestQuit;
@property(nonatomic, assign) TracelineNotesSafe notesSafe;
@property(nonatomic, assign) BOOL waiting;
@property(nonatomic, assign) BOOL approved;
@end

@implementation TracelineQuitDelegate
- (BOOL)respondsToSelector:(SEL)selector {
    return [super respondsToSelector:selector] || [self.original respondsToSelector:selector];
}

- (id)forwardingTargetForSelector:(SEL)selector {
    if ([self.original respondsToSelector:selector]) {
        return self.original;
    }
    return [super forwardingTargetForSelector:selector];
}

- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {
    (void)sender;
    // Do not retain a clean permit: a cancelled system exit may leave the app open.
    if (self.approved || self.notesSafe()) {
        return NSTerminateNow;
    }
    if (!self.waiting) {
        self.waiting = YES;
        self.requestQuit();
    }
    // Later would occupy GPUI's serial main queue. Retain the intent here,
    // return to normal events, then start a fresh termination after approval.
    return NSTerminateCancel;
}
@end

// NSApplication does not retain its delegate; keep both delegates alive for the process.
static TracelineQuitDelegate *quitDelegate;

bool traceline_quit_install(TracelineQuitRequest request, TracelineNotesSafe notesSafe) {
    if (![NSThread isMainThread] || NSApp == nil || NSApp.delegate == nil || quitDelegate != nil) {
        return false;
    }
    // A future framework termination policy needs integration, not silent replacement.
    if ([NSApp.delegate respondsToSelector:@selector(applicationShouldTerminate:)]) {
        return false;
    }
    quitDelegate = [TracelineQuitDelegate new];
    quitDelegate.original = NSApp.delegate;
    quitDelegate.requestQuit = request;
    quitDelegate.notesSafe = notesSafe;
    NSApp.delegate = quitDelegate;
    return true;
}

void traceline_quit_reply(bool allow) {
    NSCAssert([NSThread isMainThread], @"Quit replies require the main thread");
    // The framework's termination observer borrows GPUI; leave its current update first.
    dispatch_async(dispatch_get_main_queue(), ^{
        quitDelegate.approved = allow;
        quitDelegate.waiting = NO;
        if (allow) {
            [NSApp terminate:nil];
        }
    });
}

import AVFAudio
import Combine
import MediaPlayer

@MainActor
final class PlayerModel: ObservableObject {
    enum State: String { case stopped = "Stopped", playing = "Playing", paused = "Paused" }

    @Published private(set) var score = Score.attic
    @Published private(set) var state = State.stopped
    @Published private(set) var elapsed: TimeInterval = 0
    @Published private(set) var error: String?

    private let session = AVAudioSession.sharedInstance()
    private var run: AudioRun?
    private var sessionActive = false
    private var interruptionInProgress = false
    private var resumeAfterInterruption = false
    private var drainDeadline: ContinuousClock.Instant?
    private var timer: Timer?
    private var observers: [NSObjectProtocol] = []
    private var remoteTargets: [(MPRemoteCommand, Any)] = []

    init() {
        watch(AVAudioSession.interruptionNotification, object: session) { model, note in
            model.interruption(note)
        }
        watch(AVAudioSession.routeChangeNotification, object: session) { model, note in
            let reason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            if reason == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue {
                model.routeDisconnected()
            }
        }
        watch(.AVAudioEngineConfigurationChange, object: nil) { model, note in
            guard let changed = note.object as? AVAudioEngine,
                  changed === model.run?.graph?.engine, !changed.isRunning,
                  model.state == .playing, !model.interruptionInProgress else { return }
            model.run?.setRunning(false)
            model.run?.closeGraph()
            model.startPlayback()
        }
        watch(AVAudioSession.mediaServicesWereLostNotification, object: session) { model, _ in
            model.mediaServicesChanged()
        }
        watch(AVAudioSession.mediaServicesWereResetNotification, object: session) { model, _ in
            model.mediaServicesChanged()
        }

        let remote = MPRemoteCommandCenter.shared()
        add(remote.playCommand) { $0.play() }
        add(remote.pauseCommand) { $0.pause() }
        publishNowPlaying()
        let timer = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    deinit {
        timer?.invalidate()
        observers.forEach(NotificationCenter.default.removeObserver)
        for (command, target) in remoteTargets { command.removeTarget(target) }
        run = nil
        if sessionActive { try? session.setActive(false, options: .notifyOthersOnDeactivation) }
    }

    func select(_ score: Score) {
        guard self.score != score else { return }
        stop()
        self.score = score
    }

    func play() {
        guard state != .playing else { return }
        interruptionInProgress = false
        resumeAfterInterruption = false
        startPlayback()
    }

    private func startPlayback() {
        error = nil
        drainDeadline = nil
        if state == .stopped { run = nil }
        do {
            if run == nil { run = try AudioRun(score: score) }
            try session.setCategory(.playback, mode: .default)
            try session.setActive(true)
            sessionActive = true
            run?.setRunning(true)
            try run?.startGraph()
            state = .playing
        } catch {
            run?.setRunning(false)
            releaseGraph()
            if state == .playing { state = .paused }
            self.error = error.localizedDescription
        }
        tick()
        publishNowPlaying()
    }

    func pause() {
        resumeAfterInterruption = false
        guard state == .playing else { return }
        run?.setRunning(false)
        state = .paused
        beginDrain()
        tick()
        publishNowPlaying()
    }

    func stop() {
        resumeAfterInterruption = false
        error = nil
        guard state != .stopped else { return }
        run?.setRunning(false)
        state = .stopped
        elapsed = 0
        beginDrain()
        tick()
        publishNowPlaying()
    }

    private func beginDrain() {
        // If the route stops pulling, there is no audible fade left to wait for.
        drainDeadline = .now + .milliseconds(300)
    }

    private func tick() {
        if state != .stopped, let run {
            let current = run.elapsed
            if elapsed != current { elapsed = current }
        }
        if let deadline = drainDeadline,
           run?.isQuiet != false || run?.graph?.engine.isRunning != true || .now >= deadline {
            releaseGraph()
            if state == .stopped { run = nil }
            else if let run { elapsed = run.elapsed }
            publishNowPlaying()
        }
    }

    private func releaseGraph() {
        drainDeadline = nil
        run?.closeGraph()
        if sessionActive {
            do {
                try session.setActive(false, options: .notifyOthersOnDeactivation)
                sessionActive = false
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func interruption(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
              let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
        switch type {
        case .began:
            if note.userInfo?[AVAudioSessionInterruptionReasonKey] as? UInt ==
                AVAudioSession.InterruptionReason.routeDisconnected.rawValue {
                sessionActive = false
                routeDisconnected()
                return
            }
            guard !interruptionInProgress else { return }
            interruptionInProgress = true
            resumeAfterInterruption = state == .playing
            sessionActive = false
            suspendOutput()
        case .ended:
            guard interruptionInProgress else { return }
            interruptionInProgress = false
            let options = note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            let shouldResume = resumeAfterInterruption && state == .paused &&
                AVAudioSession.InterruptionOptions(rawValue: options).contains(.shouldResume)
            resumeAfterInterruption = false
            if shouldResume { startPlayback() }
        @unknown default: break
        }
    }

    private func routeDisconnected() {
        resumeAfterInterruption = false
        suspendOutput()
    }

    private func mediaServicesChanged() {
        interruptionInProgress = false
        resumeAfterInterruption = false
        sessionActive = false
        suspendOutput()
    }

    private func suspendOutput() {
        run?.setRunning(false)
        if state == .playing { state = .paused }
        releaseGraph()
        if state == .stopped { run = nil }
        tick()
        publishNowPlaying()
    }

    private func watch(_ name: Notification.Name, object: AnyObject?,
                       _ handle: @escaping @MainActor (PlayerModel, Notification) -> Void) {
        let deliver: @MainActor (Notification) -> Void = { [weak self] note in
            if let self { handle(self, note) }
        }
        let token = NotificationCenter.default.addObserver(forName: name, object: object, queue: nil) { note in
            DispatchQueue.main.async { deliver(note) }
        }
        observers.append(token)
    }

    private func add(_ command: MPRemoteCommand, _ action: @escaping @MainActor (PlayerModel) -> Void) {
        let deliver: @MainActor () -> Void = { [weak self] in
            if let self { action(self) }
        }
        let target = command.addTarget { _ in
            DispatchQueue.main.async { deliver() }
            return .success
        }
        remoteTargets.append((command, target))
    }

    private func publishNowPlaying() {
        let remote = MPRemoteCommandCenter.shared()
        remote.playCommand.isEnabled = state == .paused && !interruptionInProgress
        remote.pauseCommand.isEnabled = state == .playing || resumeAfterInterruption
        MPNowPlayingInfoCenter.default().nowPlayingInfo = state == .stopped ? nil : [
            MPMediaItemPropertyTitle: score.rawValue,
            MPMediaItemPropertyArtist: "Traceline Ambient",
            MPNowPlayingInfoPropertyElapsedPlaybackTime: elapsed,
            MPNowPlayingInfoPropertyPlaybackRate: state == .playing ? 1.0 : 0.0,
        ]
    }
}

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
    #if DEBUG
    let probe = ProcessInfo.processInfo.arguments.contains("--observe-mixer") ? TAMixerProbe() : nil
    @Published private(set) var outputReport = "0,0,0,0"
    #endif

    private let session = AVAudioSession.sharedInstance()
    private var run: AudioRun?
    private var sessionActive = false
    private var interruptionInProgress = false
    private var resumeAfterInterruption = false
    private enum Drain {
        case rendering(until: ContinuousClock.Instant)
        case presenting(until: ContinuousClock.Instant)
    }

    private var drain: Drain?
    private var playAfterDrain = false
    private var outputIDs = Set<String>()
    private var externalOutputIDs = Set<String>()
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
            } else if reason == AVAudioSession.RouteChangeReason.newDeviceAvailable.rawValue,
                      model.state == .playing {
                let previous = note.userInfo?[AVAudioSessionRouteChangePreviousRouteKey] as? AVAudioSessionRouteDescription
                model.rememberReplacement(previous: previous)
            }
        }
        watch(.AVAudioEngineConfigurationChange, object: nil) { model, note in
            guard let changed = note.object as? AVAudioEngine,
                  changed === model.run?.graph?.engine, !changed.isRunning,
                  model.state == .playing, !model.interruptionInProgress else { return }
            model.run?.setRunning(false)
            model.run?.closeGraph()
            model.startPlayback(automatic: true)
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
        if drain != nil {
            playAfterDrain = true
            publishNowPlaying()
        } else {
            startPlayback()
        }
    }

    private var canRecoverOnCurrentOutput: Bool {
        let current = Set(session.currentRoute.outputs.map(\.uid))
        return !outputIDs.isEmpty && !current.isEmpty && externalOutputIDs.isSubset(of: current)
    }

    private func isExternal(_ port: AVAudioSessionPortDescription) -> Bool {
        port.portType != .builtInSpeaker && port.portType != .builtInReceiver
    }

    private func rememberOutput() {
        let outputs = session.currentRoute.outputs
        outputIDs = Set(outputs.map(\.uid))
        externalOutputIDs = Set(outputs.filter(isExternal).map(\.uid))
    }

    private func rememberReplacement(previous: AVAudioSessionRouteDescription?) {
        let outputs = session.currentRoute.outputs
        let prior = previous.map { Set($0.outputs.map(\.uid)) } ?? outputIDs
        let replacement = outputs.allSatisfy(isExternal) && outputs.contains { !prior.contains($0.uid) }
        if canRecoverOnCurrentOutput || replacement { rememberOutput() }
    }

    private func startPlayback(automatic: Bool = false) {
        // Activation can itself change the route. An output that disappeared
        // must not be bypassed by recovery before its notification arrives.
        guard !automatic || canRecoverOnCurrentOutput else { suspendOutput(); return }
        error = nil
        if state == .stopped { run = nil }
        do {
            if run == nil { run = try AudioRun(score: score) }
            if !sessionActive {
                try session.setCategory(.playback, mode: .default)
                try session.setActive(true)
                sessionActive = true
            }
            guard !automatic || canRecoverOnCurrentOutput else { suspendOutput(); return }
            rememberOutput()
            #if DEBUG
            run?.probe = probe
            #endif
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
        playAfterDrain = false
        guard state == .playing else { publishNowPlaying(); return }
        beginDrain()
        state = .paused
        tick()
        publishNowPlaying()
    }

    func stop() {
        resumeAfterInterruption = false
        playAfterDrain = false
        error = nil
        guard state != .stopped else { publishNowPlaying(); return }
        beginDrain()
        state = .stopped
        elapsed = 0
        if drain == nil { run = nil }
        tick()
        publishNowPlaying()
    }

    private var presentationTime: Duration {
        let graphLatency = run?.graph?.presentationLatency ?? 0
        return .seconds(max(graphLatency, session.outputLatency) + session.ioBufferDuration)
    }

    private func beginDrain() {
        guard drain == nil, run?.graph != nil else { return }
        #if DEBUG
        probe?.armDrain()
        #endif
        run?.setRunning(false)
        // A running graph that has stopped pulling must not hold transport forever.
        drain = .rendering(until: .now + presentationTime + .milliseconds(300))
    }

    private func tick() {
        #if DEBUG
        if let probe {
            let pcm = probe.reading()
            let report = "\(pcm.rate),\(pcm.channels),\(pcm.audibleBlocks),\(pcm.presentedDrain)"
            if outputReport != report { outputReport = report }
        }
        #endif
        if state != .stopped, let run {
            let current = run.elapsed
            if elapsed != current { elapsed = current }
        }
        guard let drain else { return }
        guard run?.graph?.engine.isRunning == true else { finishDrain(); return }
        switch drain {
        case .rendering(let deadline):
            if run?.isQuiet == true {
                // Rust has submitted the fade, but the output can still own it.
                self.drain = .presenting(until: .now + presentationTime)
            } else if .now >= deadline {
                finishDrain()
            }
        case .presenting(let deadline):
            if .now >= deadline { finishDrain() }
        }
    }

    private func finishDrain() {
        let play = playAfterDrain && canRecoverOnCurrentOutput
        playAfterDrain = false
        releaseGraph(keepSession: play)
        if state == .stopped { run = nil }
        else if let run { elapsed = run.elapsed }
        if play { startPlayback(automatic: true) }
        else { publishNowPlaying() }
    }

    private func releaseGraph(keepSession: Bool = false) {
        drain = nil
        run?.closeGraph()
        if sessionActive && !keepSession {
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
            if shouldResume { startPlayback(automatic: true) }
            else { publishNowPlaying() }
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
        playAfterDrain = false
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
        remote.pauseCommand.isEnabled = state == .playing || resumeAfterInterruption || playAfterDrain
        MPNowPlayingInfoCenter.default().nowPlayingInfo = state == .stopped ? nil : [
            MPMediaItemPropertyTitle: score.rawValue,
            MPMediaItemPropertyArtist: "Traceline Ambient",
            MPNowPlayingInfoPropertyElapsedPlaybackTime: elapsed,
            MPNowPlayingInfoPropertyPlaybackRate: state == .playing ? 1.0 : 0.0,
        ]
    }
}

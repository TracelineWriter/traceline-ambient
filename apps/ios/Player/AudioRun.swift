import AVFAudio
import TracelineAmbientBridge

final class AudioRun {
    static let rate: UInt32 = 48_000
    private let player: OpaquePointer
    private(set) var graph: Graph?
    #if DEBUG
    var probe: TAMixerProbe?
    #endif

    init(work: Work) throws {
        let handle: OpaquePointer?
        switch work.source {
        case .score(let score):
            if let local = score.local {
                handle = ta_player_from_score(local.handle, Self.rate, 1, Self.rate / 200)
            } else {
                let url = try score.url()
                handle = url.withUnsafeFileSystemRepresentation { path in
                    ta_player_open(path, Self.rate, 1, Self.rate / 200)
                }
            }
        case .playlist(let playlist):
            handle = ta_player_open_playlist(playlist.handle, Self.rate, 1, Self.rate / 200)
        }
        guard let handle else { throw PlayerError.prepare }
        player = handle
    }

    deinit {
        graph?.close()
        ta_player_destroy(player)
    }

    var elapsed: TimeInterval { Double(ta_player_frames(player)) / Double(Self.rate) }
    enum Result: UInt32 { case active, ended, unavailable }
    var sequence: (part: Int, result: Result, elapsed: TimeInterval) {
        let state = ta_player_sequence_state(player)
        return (Int(state.part), Result(rawValue: state.status) ?? .unavailable,
                Double(state.part_frames) / Double(Self.rate))
    }

    var isQuiet: Bool { ta_player_is_quiet(player) }

    func setRunning(_ running: Bool) { ta_player_set_running(player, running) }

    func startGraph() throws {
        if graph == nil {
            let graph = try Graph(player: player)
            #if DEBUG
            if let probe { graph.installProbe(probe) }
            #endif
            self.graph = graph
        }
        if let graph, !graph.engine.isRunning { try graph.engine.start() }
    }

    func closeGraph() {
        graph?.close()
        graph = nil
    }

    final class Graph {
        let engine = AVAudioEngine()
        private let source: TAAudioSource
        var presentationLatency: TimeInterval { source.node.outputPresentationLatency }

        #if DEBUG
        private var hasProbe = false

        func installProbe(_ probe: TAMixerProbe) {
            source.observeDrains(with: probe)
            probe.observe(engine.mainMixerNode)
            hasProbe = true
        }
        #endif

        init(player: OpaquePointer) throws {
            let output = engine.outputNode.outputFormat(forBus: 0)
            guard output.channelCount > 0, output.sampleRate > 0,
                  let format = AVAudioFormat(commonFormat: .pcmFormatFloat32,
                                             sampleRate: Double(AudioRun.rate),
                                             channels: 2, interleaved: false) else {
                throw PlayerError.output
            }
            source = TAAudioSource(player: player, format: format)
            engine.attach(source.node)
            // Keep the score clock independent of route rate and channel layout.
            engine.connect(source.node, to: engine.mainMixerNode, format: format)
            engine.prepare()
        }

        func close() {
            source.retire()
            engine.stop()
            #if DEBUG
            if hasProbe { engine.mainMixerNode.removeTap(onBus: 0) }
            #endif
            engine.detach(source.node)
        }
    }
}

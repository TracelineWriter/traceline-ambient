import SwiftUI

@main
struct TracelineAmbientApp: App {
    @StateObject private var player = PlayerModel()

    var body: some Scene {
        WindowGroup { PlayerView(player: player) }
    }
}

struct PlayerView: View {
    @ObservedObject var player: PlayerModel
    @State private var showsCredits = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    playback
                    scores
                }
                .frame(maxWidth: 480)
                .padding(20)
                .frame(maxWidth: .infinity)
            }
            .background(Color(uiColor: .systemGroupedBackground))
            #if DEBUG
            .overlay(alignment: .bottomTrailing) {
                if player.probe != nil {
                    Color.clear.frame(width: 1, height: 1)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("Mixer output")
                        .accessibilityValue(player.outputReport)
                        .accessibilityIdentifier("mixer-output")
                }
            }
            #endif
            .navigationTitle("Traceline Ambient")
            .toolbar {
                Button("Sample credits", systemImage: "info.circle") { showsCredits = true }
                    .accessibilityIdentifier("credits")
            }
            .sheet(isPresented: $showsCredits) { CreditsView() }
        }
    }

    private var playback: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("SELECTED SCORE")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(player.score.title)
                .font(.largeTitle.bold())
                .accessibilityIdentifier("selected-score")
            HStack {
                Text(player.state.rawValue)
                    .foregroundStyle(player.state == .playing ? Color.accentColor : .secondary)
                    .accessibilityIdentifier("playback-state")
                Spacer()
                Text(Duration.seconds(Int(player.elapsed)).formatted(.time(pattern: .minuteSecond)))
                    .monospacedDigit()
                    .accessibilityLabel("Elapsed time")
                    .accessibilityValue(Duration.seconds(Int(player.elapsed)).formatted(.time(pattern: .minuteSecond)))
                    .accessibilityIdentifier("elapsed-time")
            }
            Divider()
            ViewThatFits(in: .horizontal) {
                HStack { controls }
                VStack(alignment: .leading) { controls }
            }
            if let error = player.error {
                Text(error).font(.footnote).foregroundStyle(.secondary)
            }
        }
        .padding(20)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: 20))
    }

    @ViewBuilder private var controls: some View {
        Button("Play", systemImage: "play.fill", action: player.play)
            .buttonStyle(.borderedProminent)
            .disabled(player.state == .playing)
            .accessibilityIdentifier("play")
        Button("Pause", systemImage: "pause.fill", action: player.pause)
            .buttonStyle(.bordered)
            .disabled(player.state != .playing)
            .accessibilityIdentifier("pause")
        Button("Stop", systemImage: "stop.fill", action: player.stop)
            .buttonStyle(.bordered)
            .disabled(player.state == .stopped)
            .accessibilityIdentifier("stop")
    }

    private var scores: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Bundled scores").font(.headline).accessibilityAddTraits(.isHeader)
            ForEach(Score.bundled) { score in
                Button {
                    player.select(score)
                    player.play()
                } label: {
                    HStack {
                        Text(score.title)
                        Spacer()
                        if score == player.score {
                            Image(systemName: "checkmark").foregroundStyle(Color.accentColor)
                        }
                    }
                    .padding(16)
                    .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: 12))
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(score == player.score ? .isSelected : [])
                .accessibilityIdentifier("score-\(score.id)")
            }
        }
    }
}

private struct CreditsView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var credits = "Credits are unavailable."

    var body: some View {
        NavigationStack {
            ScrollView {
                Text(credits)
                    .textSelection(.enabled)
                    .frame(maxWidth: 560, alignment: .leading)
                    .padding(20)
                    .accessibilityIdentifier("sample-attributions")
            }
            .navigationTitle("Sample credits")
            .toolbar { Button("Done") { dismiss() } }
            .task {
                if let url = Bundle.main.url(forResource: "SampleCredits", withExtension: "txt"),
                   let text = try? String(contentsOf: url, encoding: .utf8) { credits = text }
            }
        }
    }
}

import XCTest

final class TransportTests: XCTestCase {
    private var app: XCUIApplication!
    private var elapsed: XCUIElement { app.descendants(matching: .any)["elapsed-time"].firstMatch }

    private var seconds: Int {
        let fields = (elapsed.value as? String ?? "").split(separator: ":").compactMap { Int($0) }
        return fields.count == 2 ? fields[0] * 60 + fields[1] : -1
    }

    private struct Mixer {
        let rate: Int
        let channels: Int
        let audible: Int
        let drain: Int
    }

    private var mixer: Mixer? {
        let element = app.descendants(matching: .any)["mixer-output"].firstMatch
        guard element.exists, let raw = element.value as? String else { return nil }
        let fields = raw.split(separator: ",").compactMap { Int($0) }
        guard fields.count == 4 else { return nil }
        return Mixer(rate: fields[0], channels: fields[1], audible: fields[2], drain: fields[3])
    }

    func testBundledPlaybackTransport() throws {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments += ["--observe-mixer"]
        app.launch()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        assertStable(seconds: 0, audible: 0)
        XCTAssertEqual(try XCTUnwrap(mixer).rate, 0)
        keep("Attic ready on launch")

        app.buttons["score-foundry"].tap()
        assertScreen(score: "Foundry", state: "Stopped", seconds: 0)
        assertStable(seconds: 0, audible: 0)
        keep("Foundry selected without starting")
        app.buttons["play"].tap()
        waitUntil("Foundry advances") { self.seconds >= 3 }
        assertScreen(score: "Foundry", state: "Playing")
        keep("Foundry playing")
        let foundry = try requireSignal(after: 0)

        app.buttons["pause"].tap()
        assertScreen(score: "Foundry", state: "Paused")
        let paused = seconds
        XCTAssertGreaterThanOrEqual(paused, 3)
        let pausedMixer = try requireDrain(after: foundry.drain, action: "Pause")
        assertStable(seconds: paused, audible: pausedMixer.audible)
        keep("Foundry paused with elapsed time")
        app.buttons["play"].tap()
        assertScreen(score: "Foundry", state: "Playing")
        XCTAssertGreaterThanOrEqual(seconds, paused)
        waitUntil("Foundry continues from pause") { self.seconds > paused }
        let resumed = try requireSignal(after: pausedMixer.audible)

        app.buttons["stop"].tap()
        assertScreen(score: "Foundry", state: "Stopped", seconds: 0)
        let stopped = try requireDrain(after: resumed.drain, action: "Stop")
        assertStable(seconds: 0, audible: stopped.audible)
        keep("Foundry stopped at zero")

        app.buttons["play"].tap()
        waitUntil("The same Foundry score restarts") { (self.mixer?.audible ?? 0) > stopped.audible }
        assertScreen(score: "Foundry", state: "Playing")
        XCTAssertLessThan(seconds, paused)
        let restarted = try requireSignal(after: stopped.audible)
        app.buttons["score-attic"].tap()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        let switched = try requireDrain(after: restarted.drain, action: "Switching scores")
        assertStable(seconds: 0, audible: switched.audible)
        keep("Attic selected during Foundry playback, then stopped")
        app.buttons["play"].tap()
        waitUntil("Attic advances") { self.seconds > 0 }
        assertScreen(score: "Attic", state: "Playing")
        _ = try requireSignal(after: switched.audible)
        app.buttons["stop"].tap()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)

        app.buttons["credits"].tap()
        let credits = app.staticTexts["sample-attributions"]
        waitUntil("Sample credits include the built-in sound sources") {
            credits.exists && ["Jeffrey Learman", "Versilian Studios", "Alexander Holm"].allSatisfy {
                credits.label.contains($0)
            }
        }
        keep("Built-in sample credits")
        app.terminate()
    }

    func testBundledAlbumPartPlays() throws {
        // A released album part must play with its shared notation from the bundle.
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments += ["--observe-mixer"]
        app.launch()

        let title = "Blazing Rides I: the oath"
        app.buttons["score-blazing-rides-1"].tap()
        assertScreen(score: title, state: "Stopped", seconds: 0)
        keep("Album part selected")
        app.buttons["play"].tap()
        assertScreen(score: title, state: "Playing")
        waitUntil("The album part advances") { self.seconds > 0 }
        _ = try requireSignal(after: 0)
        keep("Album part playing")
    }

    private func assertScreen(score: String, state: String, seconds expected: Int? = nil,
                              file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(app.staticTexts["selected-score"].label, score, file: file, line: line)
        XCTAssertEqual(app.staticTexts["playback-state"].label, state, file: file, line: line)
        if let expected { XCTAssertEqual(seconds, expected, file: file, line: line) }
        print("Transport: \(score), \(state), \(seconds)s")
    }

    private func waitUntil(_ description: String, _ predicate: @escaping () -> Bool) {
        let check = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in predicate() }, object: nil)
        XCTAssertEqual(XCTWaiter.wait(for: [check], timeout: 8), .completed, description)
    }

    private func assertStable(seconds expected: Int, audible: Int) {
        let change = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in
            self.seconds != expected || self.mixer?.audible != audible
        }, object: nil)
        change.isInverted = true
        XCTAssertEqual(XCTWaiter.wait(for: [change], timeout: 1.3), .completed)
    }

    private func requireDrain(after drain: Int, action: String) throws -> Mixer {
        waitUntil("\(action) presents quiet PCM after the source fade") { self.mixer?.drain == drain + 1 }
        let output = try XCTUnwrap(mixer)
        print("Mixer: \(action) presented quiet PCM after source fade \(output.drain)")
        return output
    }

    private func requireSignal(after count: Int) throws -> Mixer {
        waitUntil("Mixer output contains nonzero Float32 PCM") { (self.mixer?.audible ?? 0) > count }
        let output = try XCTUnwrap(mixer)
        XCTAssertGreaterThan(output.rate, 0)
        XCTAssertGreaterThan(output.channels, 0)
        print("Mixer: Float32, \(output.rate) Hz, \(output.channels) channels, \(output.audible) blocks above -120 dBFS")
        return output
    }

    private func keep(_ name: String) {
        let screenshot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        screenshot.name = name
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }
}

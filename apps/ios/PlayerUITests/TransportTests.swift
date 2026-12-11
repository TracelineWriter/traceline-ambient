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
        // A bundled row tap starts or resumes playback without changing the controls.
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments += ["--observe-mixer"]
        app.launch()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        assertStable(seconds: 0, audible: 0)
        XCTAssertEqual(try XCTUnwrap(mixer).rate, 0)
        keep("Attic ready on launch")

        let foundryRow = app.buttons["score-foundry"]
        foundryRow.tap()
        assertScreen(score: "Foundry", state: "Playing")
        keep("Foundry playing after one tap")
        let foundry = try requireSignal(after: 0)
        waitUntil("Foundry advances after the row tap") { self.seconds >= 3 }

        app.buttons["pause"].tap()
        assertScreen(score: "Foundry", state: "Paused")
        let paused = seconds
        XCTAssertGreaterThanOrEqual(paused, 3)
        let pausedMixer = try requireDrain(after: foundry.drain, action: "Pause")
        assertStable(seconds: paused, audible: pausedMixer.audible)
        keep("Foundry paused with elapsed time")
        foundryRow.tap()
        assertScreen(score: "Foundry", state: "Playing")
        XCTAssertGreaterThanOrEqual(seconds, paused)
        waitUntil("Tapping paused Foundry continues from its held position") { self.seconds > paused }
        let resumed = try requireSignal(after: pausedMixer.audible)

        let beforeRetap = seconds
        foundryRow.tap()
        assertScreen(score: "Foundry", state: "Playing")
        XCTAssertGreaterThanOrEqual(seconds, beforeRetap)
        waitUntil("Tapping playing Foundry leaves its clock advancing") { self.seconds > beforeRetap }
        let continuing = try requireSignal(after: resumed.audible)
        XCTAssertEqual(continuing.drain, resumed.drain)

        app.buttons["stop"].tap()
        assertScreen(score: "Foundry", state: "Stopped", seconds: 0)
        let stopped = try requireDrain(after: continuing.drain, action: "Stop")
        assertStable(seconds: 0, audible: stopped.audible)
        keep("Foundry stopped at zero")

        foundryRow.tap()
        assertScreen(score: "Foundry", state: "Playing", seconds: 0)
        let restarted = try requireSignal(after: stopped.audible)
        waitUntil("Foundry builds up elapsed time before the switch") { self.seconds >= 5 }

        // XCTest can hit the status bar when it resolves a row clipped by the navigation bar.
        app.scrollViews.firstMatch.swipeDown(velocity: .fast)
        let atticRow = app.buttons["score-attic"]
        XCTAssertTrue(atticRow.isHittable)
        XCTAssertGreaterThan(atticRow.frame.minY, app.navigationBars.firstMatch.frame.maxY)
        atticRow.tap()
        XCTAssertEqual(app.staticTexts["selected-score"].label, "Attic")
        let switched = try requireDrain(after: restarted.drain, action: "Switching from Foundry to Attic")
        waitUntil("Attic starts after the fade") { self.app.staticTexts["playback-state"].label == "Playing" }
        assertScreen(score: "Attic", state: "Playing")
        // Accessibility queries can miss 0:00 while the new score is already rendering.
        XCTAssertTrue((0...2).contains(seconds), "Attic starts near zero, not at Foundry's elapsed time")
        keep("Attic playing after Foundry fades out")
        waitUntil("Attic advances after the row tap") { self.seconds > 0 }
        let attic = try requireSignal(after: switched.audible)
        XCTAssertEqual(attic.rate, restarted.rate)
        XCTAssertEqual(attic.channels, restarted.channels)

        app.buttons["stop"].tap()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        let atticStopped = try requireDrain(after: attic.drain, action: "Stopping Attic")
        assertStable(seconds: 0, audible: atticStopped.audible)
        app.buttons["play"].tap()
        assertScreen(score: "Attic", state: "Playing")
        _ = try requireSignal(after: atticStopped.audible)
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
        // A released album part must play from one tap with its shared notation from the bundle.
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments += ["--observe-mixer"]
        app.launch()

        let title = "Blazing Rides I: the oath"
        app.buttons["score-blazing-rides-1"].tap()
        assertScreen(score: title, state: "Playing")
        keep("Album part playing after one tap")
        waitUntil("The album part advances") { self.seconds > 0 }
        _ = try requireSignal(after: 0)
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

import XCTest

final class TransportTests: XCTestCase {
    private var app: XCUIApplication!
    private var elapsed: XCUIElement { app.descendants(matching: .any)["elapsed-time"].firstMatch }

    private var seconds: Int {
        let fields = (elapsed.value as? String ?? "").split(separator: ":").compactMap { Int($0) }
        return fields.count == 2 ? fields[0] * 60 + fields[1] : -1
    }

    func testBundledPlaybackTransport() {
        // TRA-45: launch and selection are silent; Pause saves position and Stop resets it.
        continueAfterFailure = false
        app = XCUIApplication()
        app.launch()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        assertClockHolds(at: 0)
        keep("Attic ready on launch")

        app.buttons["score-foundry"].tap()
        assertScreen(score: "Foundry", state: "Stopped", seconds: 0)
        assertClockHolds(at: 0)
        keep("Foundry selected without starting")
        app.buttons["play"].tap()
        waitUntil("Foundry advances") { self.seconds >= 3 }
        assertScreen(score: "Foundry", state: "Playing")
        keep("Foundry playing")

        app.buttons["pause"].tap()
        assertScreen(score: "Foundry", state: "Paused")
        let paused = seconds
        XCTAssertGreaterThanOrEqual(paused, 3)
        assertClockHolds(at: paused)
        keep("Foundry paused with elapsed time")
        app.buttons["play"].tap()
        assertScreen(score: "Foundry", state: "Playing")
        XCTAssertGreaterThanOrEqual(seconds, paused)
        waitUntil("Foundry continues from pause") { self.seconds > paused }

        app.buttons["stop"].tap()
        assertScreen(score: "Foundry", state: "Stopped", seconds: 0)
        assertClockHolds(at: 0)
        keep("Foundry stopped at zero")
        app.buttons["score-attic"].tap()
        assertScreen(score: "Attic", state: "Stopped", seconds: 0)
        app.buttons["play"].tap()
        waitUntil("Attic advances") { self.seconds > 0 }
        assertScreen(score: "Attic", state: "Playing")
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

    private func assertClockHolds(at expected: Int) {
        let change = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in self.seconds != expected }, object: nil)
        change.isInverted = true
        XCTAssertEqual(XCTWaiter.wait(for: [change], timeout: 1.3), .completed)
    }

    private func keep(_ name: String) {
        let screenshot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        screenshot.name = name
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }
}

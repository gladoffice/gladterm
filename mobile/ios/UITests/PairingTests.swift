import XCTest

final class PairingTests: XCTestCase {
    func testInvalidInvitationShowsRecoveryInEnglish() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        app.buttons["joinShare"].tap()
        let field = app.secureTextFields["invitation"]
        field.tap()
        field.typeText("notacode")
        app.buttons["pairConnect"].tap()
        XCTAssertTrue(app.staticTexts["Use a GladTerm sharing code from your computer."].waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["pairConnect"].isEnabled)
    }

    func testUnusedInvitationCanBeTriedAgain() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        app.buttons["joinShare"].tap()
        let field = app.secureTextFields["invitation"]
        field.tap()
        // A valid code for ws://127.0.0.1:1/, where nothing listens.
        field.typeText("gladterm://pair/d3M6Ly8xMjcuMC4wLjE6MS8#" + String(repeating: "A", count: 43))
        app.buttons["pairConnect"].tap()
        func text(_ part: String) -> XCUIElement {
            app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", part)).firstMatch
        }
        XCTAssertTrue(app.buttons["Reconnect"].waitForExistence(timeout: 20))
        app.buttons["Reconnect"].tap()
        XCTAssertTrue(app.buttons["Reconnect"].waitForExistence(timeout: 20))
        XCTAssertTrue(text("local network access").exists)
        // An expired code looks the same, so the way to a new one is there as well.
        XCTAssertTrue(text("scan a new code").exists)
        let back = app.buttons.matching(NSPredicate(format: "label == 'Back to hosts'"))
        XCTAssertEqual(back.count, 2)
        back.element(boundBy: 1).tap()
        XCTAssertTrue(app.buttons["joinShare"].waitForExistence(timeout: 5))
    }

    func testBackgroundClearsUnsubmittedInvitationAfterRotation() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        app.buttons["joinShare"].tap()
        let field = app.secureTextFields["invitation"]
        field.tap()
        field.typeText("unfinished")
        defer { XCUIDevice.shared.orientation = .portrait }
        XCUIDevice.shared.orientation = .landscapeLeft
        let connect = app.buttons["pairConnect"]
        XCTAssertTrue(connect.isEnabled)
        XCUIDevice.shared.press(.home)
        // A slow simulator needed almost 5 seconds even in a run that passed.
        XCTAssertTrue(app.wait(for: .runningBackground, timeout: 20)
                      || app.state == .runningBackgroundSuspended)
        app.activate()
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        XCTAssertFalse(connect.isEnabled)
    }

    func testRestrictedAuthorizationAndDeviceKeySurviveRelaunch() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)"]
        func openKey() -> String {
            app.launch()
            app.buttons["deviceKey"].tap()
            let line = app.staticTexts["authorization"]
            XCTAssertTrue(line.waitForExistence(timeout: 10))
            XCTAssertTrue(line.label.hasPrefix("restrict,command=\"sh -c '"))
            XCTAssertTrue(line.label.contains("; exec gladterm mobile'\" ssh-ed25519 "))
            return line.label
        }

        let first = openKey()
        app.segmentedControls.buttons.element(boundBy: 1).tap()
        XCTAssertEqual(app.staticTexts["authorization"].label,
                       first.replacingOccurrences(of: " mobile'", with: " mobile --control'"))
        app.buttons["copyAuthorization"].tap()
        XCTAssertEqual(app.buttons["copyAuthorization"].label, "已复制授权行")
        app.terminate()
        XCTAssertEqual(openKey(), first)
    }

    func testReplacingDeviceKeyNeedsConfirmation() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        app.buttons["deviceKey"].tap()
        let line = app.staticTexts["authorization"]
        XCTAssertTrue(line.waitForExistence(timeout: 10))
        let first = line.label
        let created = app.staticTexts["New key created. Add its authorization line to each host."]

        app.buttons["newKey"].tap()
        app.alerts.buttons["Cancel"].tap()
        XCTAssertFalse(created.waitForExistence(timeout: 2))
        XCTAssertEqual(line.label, first)

        app.segmentedControls.buttons.element(boundBy: 1).tap()
        app.buttons["newKey"].tap()
        app.alerts.buttons["Replace key"].tap()
        XCTAssertTrue(created.waitForExistence(timeout: 10))
        let second = line.label
        XCTAssertNotEqual(second, first)
        XCTAssertFalse(second.contains("--control"))

        app.terminate()
        app.launch()
        app.buttons["deviceKey"].tap()
        XCTAssertTrue(line.waitForExistence(timeout: 10))
        XCTAssertEqual(line.label, second)
    }

    func testDeniedCameraOffersSettings() {
        let app = XCUIApplication()
        app.resetAuthorizationStatus(for: .camera)
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        app.buttons["joinShare"].tap()
        app.buttons["Scan QR code"].tap()
        let prompt = XCUIApplication(bundleIdentifier: "com.apple.springboard").alerts.firstMatch
        XCTAssertTrue(prompt.waitForExistence(timeout: 10))
        prompt.buttons.element(boundBy: 0).tap()
        XCTAssertTrue(app.buttons["openSettings"].waitForExistence(timeout: 5))
    }

    func testPairedTerminal() throws {
        guard let pipe = ProcessInfo.processInfo.environment["INVITATION"] else {
            throw XCTSkip("Run it with mobile/ios/Tests/simulator.py")
        }
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)"]
        app.launch()
        defer { XCUIDevice.shared.orientation = .portrait }
        func text(_ part: String) -> XCUIElement {
            app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", part)).firstMatch
        }
        func expect(_ part: String, line: UInt = #line) {
            XCTAssertTrue(text(part).waitForExistence(timeout: 20), part, line: line)
        }

        func join(_ pipe: String) throws {
            app.buttons["joinShare"].tap()
            let code = app.secureTextFields["invitation"]
            code.tap()
            // The computer creates the invitation now. It lasts only two minutes.
            let invitation = try XCTUnwrap(FileHandle(forReadingAtPath: pipe)).readDataToEndOfFile()
            code.typeText(String(decoding: invitation, as: UTF8.self))
            app.buttons["pairConnect"].tap()
            expect("Control allowed")
        }

        try join(pipe)
        // The host closes a connection that is silent for 30 seconds.
        sleep(35)
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'PTY 1'")).firstMatch.tap()
        expect("Ready")
        app.buttons["Take control"].tap()
        expect("In control")

        // The question changes while a finger holds Enter. Only the next tap may answer.
        app.buttons["Tab"].tap()
        expect("First?")
        XCTAssertFalse(text("Second?").exists)
        app.buttons["Enter"].press(forDuration: 25)
        expect("Second?")
        XCTAssertFalse(text("received").waitForExistence(timeout: 2))
        app.buttons["Esc"].tap()
        expect("received 1b")

        let draft = app.textFields.firstMatch
        draft.tap()
        draft.typeText("你好")
        for orientation in [UIDeviceOrientation.landscapeLeft, .portrait] {
            XCUIDevice.shared.orientation = orientation
            XCTAssertEqual(draft.value as? String, "你好")
            XCTAssertFalse(app.buttons["Enter"].isEnabled)
        }
        app.buttons["Send"].tap()
        expect("text 你好")
        draft.tap()
        draft.typeText("kept")
        app.buttons["Release"].tap()
        // The computer revokes the share as soon as it has control again.
        expect("Open sharing on your computer")
        expect("Not sent")
        expect("kept")

        // The answer to this line never comes.
        app.buttons.matching(NSPredicate(format: "label == 'Back to hosts'")).firstMatch.tap()
        try join(pipe + ".2")
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'PTY 1'")).firstMatch.tap()
        app.buttons["Take control"].tap()
        expect("In control")
        draft.tap()
        draft.typeText("kept line " + String(repeating: "x", count: 300))
        app.buttons["Send"].tap()
        expect("Delivery unknown")
        expect("kept line x")
        XCTAssertFalse(text("Not sent").exists)

        // simulator.py checks that the line arrived only once.
        app.buttons.matching(NSPredicate(format: "label == 'Back to hosts'")).firstMatch.tap()
        try join(pipe + ".3")
        XCTAssertFalse(text("Delivery unknown").exists)
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'PTY 1'")).firstMatch.tap()
        app.buttons["Take control"].tap()
        expect("In control")
        expect("lines 1")
        sleep(2)
    }

    func testHostFormShowsValidationInFrench() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(fr)"]
        app.launch()
        app.buttons["Ajouter un hôte"].tap()
        app.buttons["Vérifier l’empreinte"].tap()
        let message = "Saisissez une adresse, un nom d’utilisateur et un port entre 1 et 65535."
        XCTAssertTrue(app.staticTexts[message].waitForExistence(timeout: 5))
    }
}

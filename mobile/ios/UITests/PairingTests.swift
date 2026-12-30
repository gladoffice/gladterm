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
        XCTAssertTrue(app.wait(for: .runningBackground, timeout: 5)
                      || app.state == .runningBackgroundSuspended)
        app.activate()
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        XCTAssertFalse(connect.isEnabled)
    }

    func testRestrictedAuthorizationAndDeviceKeySurviveRelaunch() {
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)"]
        let prefix = "restrict,command=\"~/.local/bin/gladterm mobile\" ssh-ed25519 "
        func openKey() -> String {
            app.launch()
            app.buttons["deviceKey"].tap()
            let line = app.staticTexts["authorization"]
            XCTAssertTrue(line.waitForExistence(timeout: 10))
            XCTAssertTrue(line.label.hasPrefix(prefix))
            return line.label
        }

        let first = openKey()
        app.segmentedControls.buttons.element(boundBy: 1).tap()
        XCTAssertEqual(app.staticTexts["authorization"].label,
                       first.replacingOccurrences(of: " mobile\"", with: " mobile --control\""))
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

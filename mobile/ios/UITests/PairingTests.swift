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

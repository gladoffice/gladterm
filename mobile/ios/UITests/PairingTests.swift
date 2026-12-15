import XCTest

final class PairingTests: XCTestCase {
    func testRestrictedAuthorizationAndDeviceKeySurviveRelaunch() {
        let app = XCUIApplication()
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
}

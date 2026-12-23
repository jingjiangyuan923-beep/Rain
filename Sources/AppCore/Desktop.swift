import AppKit

package func runDesktopApp(_ delegate: NSApplicationDelegate) {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    app.delegate = delegate
    NSWindow.allowsAutomaticWindowTabbing = false
    app.appearance = NSAppearance(named: .darkAqua)
    withExtendedLifetime(delegate) { app.run() }
}

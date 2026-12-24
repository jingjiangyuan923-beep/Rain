import AppKit

package func runDesktopApp(_ makeDelegate: @MainActor @autoclosure () -> NSApplicationDelegate) {
    MainActor.assumeIsolated {
        let delegate = makeDelegate()
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        app.delegate = delegate
        NSWindow.allowsAutomaticWindowTabbing = false
        app.appearance = NSAppearance(named: .darkAqua)
        withExtendedLifetime(delegate) { app.run() }
    }
}

@MainActor
package enum WindowCascade {
    /// Place a newly created window cascaded from an existing window, or bind autosave for the first window.
    package static func position(
        _ window: NSWindow,
        relativeTo reference: NSWindow?,
        autosaveName: NSWindow.FrameAutosaveName,
        offset: CGFloat = 24
    ) {
        if let reference {
            let topLeft = NSPoint(x: reference.frame.minX + offset, y: reference.frame.maxY - offset)
            window.setFrameTopLeftPoint(topLeft)
            window.setFrame(window.constrainFrameRect(window.frame, to: reference.screen), display: false)
        } else {
            window.setFrameAutosaveName(autosaveName)
        }
    }
}

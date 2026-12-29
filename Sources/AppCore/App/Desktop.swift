import AppKit
import Darwin

/// Process-wide resource limit adjustments shared by Rain and Line at launch.
package enum ResourceLimits {
    /// Default soft descriptor target for workspaces watching many directories, files, and PTYs.
    package static let preferredOpenFiles: rlim_t = 8192
    /// Value of Darwin's `RLIM_INFINITY` (`((1 << 63) - 1)`), which Clang omits from Swift imports.
    package static let unlimited: rlim_t = rlim_t(Int64.max)

    /// Computes the raised soft `RLIMIT_NOFILE` value without exceeding `hardLimit` or Darwin's
    /// `OPEN_MAX` ceiling, or returns `nil` when `softLimit` is already high enough.
    package static func targetOpenFileLimit(
        softLimit: rlim_t,
        hardLimit: rlim_t,
        desired: rlim_t = preferredOpenFiles,
        openMax: rlim_t = rlim_t(OPEN_MAX)
    ) -> rlim_t? {
        let target = min(desired, min(hardLimit, openMax))
        guard target > softLimit else { return nil }
        return target
    }

    /// Raises the current process's soft file descriptor limit if it sits below `desired`.
    package static func raiseOpenFileLimit(desired: rlim_t = preferredOpenFiles) {
        var limit = rlimit()
        guard getrlimit(RLIMIT_NOFILE, &limit) == 0,
              let target = targetOpenFileLimit(
                  softLimit: limit.rlim_cur,
                  hardLimit: limit.rlim_max,
                  desired: desired
              ) else {
            return
        }
        var updated = rlimit(rlim_cur: target, rlim_max: limit.rlim_max)
        if setrlimit(RLIMIT_NOFILE, &updated) != 0, limit.rlim_max > rlim_t(OPEN_MAX) {
            updated.rlim_max = rlim_t(OPEN_MAX)
            _ = setrlimit(RLIMIT_NOFILE, &updated)
        }
    }
}

/// Configures shared AppKit defaults, raises the file descriptor limit, and enters the main run loop.
package func runDesktopApp(_ makeDelegate: @MainActor @autoclosure () -> NSApplicationDelegate) {
    ResourceLimits.raiseOpenFileLimit()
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

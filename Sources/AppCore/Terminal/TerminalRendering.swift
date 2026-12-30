import AppKit
import os
import SwiftTerm

// SwiftTerm feeds the PTY on its own thread. Only ask the main queue for a
// renderer change after sustained output, never for each read or screen row.
private struct OutputMeter {
    var since: TimeInterval = 0
    var last: TimeInterval = 0
    var lastBusy: TimeInterval = 0
    var batches = 0
    var requested = false

    mutating func record(_ now: TimeInterval) -> Bool {
        if requested {
            if now - last <= 0.1 { lastBusy = now }
            last = now
            return false
        }
        if now - last > 0.1 || now - since > 1 {
            since = now
            batches = 0
        }
        last = now
        batches += 1
        guard batches >= 24, now - since >= 0.35 else { return false }
        requested = true
        lastBusy = now
        return true
    }
}

package extension LocalProcessTerminalView {
    /// Promotes the terminal to Metal rendering during sustained output bursts and releases it once idle.
    /// `onOutput` runs on the PTY I/O thread for every output batch, even when Metal is unavailable.
    func adaptRenderingToOutput(onOutput: @escaping @Sendable () -> Void = {}) {
        let meter = OSAllocatedUnfairLock(initialState: OutputMeter())
        let promote: @MainActor @Sendable () -> Void = { [weak self] in
            guard let self else { return }
            guard process.running, let window,
                  !suspendsRenderingWhenNotVisible || window.occlusionState.contains(.visible),
                  !isHiddenOrHasHiddenAncestor else {
                meter.withLock { $0 = OutputMeter() }
                return
            }
            do {
                metalBufferingMode = .perRowPersistent
                try setUseMetal(true)
                releaseIdleRenderer(meter: meter)
            } catch {
                // Keep the software renderer if Metal is unavailable, but keep observing output.
                setProcessOutputHandler(onOutput)
            }
        }
        setProcessOutputHandler {
            onOutput()
            let now = ProcessInfo.processInfo.systemUptime
            if meter.withLock({ $0.record(now) }) { DispatchQueue.main.async(execute: promote) }
        }
    }

    private func releaseIdleRenderer(after delay: TimeInterval = 12, meter: OSAllocatedUnfairLock<OutputMeter>) {
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self, process.running else { return }
            let remaining = 12 - (ProcessInfo.processInfo.systemUptime - meter.withLock { $0.lastBusy })
            if remaining <= 0 || isHiddenOrHasHiddenAncestor || window?.isVisible != true {
                do {
                    try setUseMetal(false)
                    meter.withLock { $0 = OutputMeter() }
                    return
                } catch {
                    // SwiftTerm may still have a frame in flight. Retry on the next check.
                }
            }
            releaseIdleRenderer(after: max(1, remaining), meter: meter)
        }
    }
}

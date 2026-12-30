import AppCore
import AppKit

@MainActor
final class TerminalFonts: NSObject {
    private let defaults: UserDefaults
    private var panel: FontPanel?
    var onChange: ((TextStyle) -> Void)?
    private(set) var style: TextStyle {
        didSet {
            defaults.set(style.size, forKey: "textSize")
            defaults.set(style.rgb, forKey: "textRGB")
            panel?.reflect(style)
            onChange?(style)
        }
    }

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        style = TextStyle(
            size: defaults.integer(forKey: "textSize"),
            rgb: defaults.object(forKey: "textRGB") as? Int ?? TextStyle.defaultRGB
        )
    }

    func close() { panel?.close() }

    func toggleFonts() {
        if panel?.isVisible == true {
            panel?.close()
        } else {
            showFonts()
        }
    }

    @objc func showFonts() {
        if panel == nil {
            let p = FontPanel(style: style)
            p.onChange = { [weak self] newStyle in self?.style = newStyle }
            panel = p
        }
        if let panel, !panel.isVisible, let window = NSApp.mainWindow {
            let frame = window.frame
            let point = NSPoint(x: frame.maxX - panel.frame.width - 14, y: frame.maxY - 46)
            panel.setFrameTopLeftPoint(point)
            panel.setFrame(panel.constrainFrameRect(panel.frame, to: window.screen), display: false)
        }
        panel?.makeKeyAndOrderFront(nil)
    }

    @objc func larger() { style.size += 1 }
    @objc func smaller() { style.size -= 1 }
    @objc func actualSize() { style.size = TextStyle.defaultSize }
}

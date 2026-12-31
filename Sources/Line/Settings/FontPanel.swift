import AppCore
import AppKit

private final class Swatch: NSButton {
    override var isFlipped: Bool { false }
    var selected = false { didSet { needsDisplay = true } }

    init(name: String, color: Int, action: Selector, target: AnyObject) {
        super.init(frame: .zero)
        self.action = action
        self.target = target
        tag = color
        isBordered = false
        title = ""
        toolTip = name
        setAccessibilityLabel(name)
        widthAnchor.constraint(equalToConstant: 26).isActive = true
        heightAnchor.constraint(equalToConstant: 26).isActive = true
    }

    required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        NSColor(tag).setFill()
        NSBezierPath(ovalIn: bounds.insetBy(dx: 2, dy: 2)).fill()
        if selected {
            let tick = NSBezierPath()
            tick.move(to: CGPoint(x: 8, y: 13))
            tick.line(to: CGPoint(x: 11.5, y: 9.5))
            tick.line(to: CGPoint(x: 18, y: 16))
            tick.lineWidth = 2
            tick.lineJoinStyle = .round
            tick.lineCapStyle = .round
            NSColor.terminalBackground.setStroke()
            tick.stroke()
        }
    }
}

@MainActor
final class FontPanel: NSPanel {
    private let sizeLabel = NSTextField(labelWithString: "")
    private let slider = NSSlider()
    private let stepper = NSStepper()
    private let well = NSColorWell()
    private var clickMonitor: Any?
    private var swatches: [Swatch] = []
    private var style: TextStyle
    var onChange: ((TextStyle) -> Void)?

    init(style: TextStyle) {
        self.style = style
        super.init(contentRect: NSRect(x: 0, y: 0, width: 324, height: 152),
                   styleMask: [.titled, .closable, .utilityWindow], backing: .buffered, defer: false)
        title = "字体设置"
        isReleasedWhenClosed = false
        isFloatingPanel = true
        hidesOnDeactivate = true
        let root = NSStackView()
        root.orientation = .vertical
        root.alignment = .leading
        root.spacing = 18
        root.translatesAutoresizingMaskIntoConstraints = false
        if let contentView {
            contentView.addSubview(root)
            NSLayoutConstraint.activate([
                root.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 20),
                root.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -20),
                root.centerYAnchor.constraint(equalTo: contentView.centerYAnchor)
            ])
        }

        func row(_ label: String, _ controls: [NSView]) {
            let name = NSTextField(labelWithString: label)
            name.widthAnchor.constraint(equalToConstant: 42).isActive = true
            let stack = NSStackView(views: [name] + controls)
            stack.spacing = 8
            stack.alignment = .centerY
            root.addArrangedSubview(stack)
            stack.widthAnchor.constraint(equalTo: root.widthAnchor).isActive = true
        }

        slider.minValue = Double(TextStyle.sizes.lowerBound)
        slider.maxValue = Double(TextStyle.sizes.upperBound)
        slider.isContinuous = true
        slider.target = self
        slider.action = #selector(resize(_:))
        slider.setAccessibilityLabel("字号")
        stepper.minValue = slider.minValue
        stepper.maxValue = slider.maxValue
        stepper.valueWraps = false
        stepper.target = self
        stepper.action = slider.action
        stepper.setAccessibilityLabel("微调字号")
        sizeLabel.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        sizeLabel.alignment = .right
        sizeLabel.widthAnchor.constraint(equalToConstant: 28).isActive = true
        row("字号", [slider, sizeLabel, stepper])

        let palette = [("月白", TextStyle.defaultRGB), ("薄荷", 0x7BE6BB), ("浅蓝", 0x85CAFF),
                       ("淡紫", 0xC3ACFF), ("琥珀", 0xFFCC82), ("珊瑚", 0xFFA9AD)]
        swatches = palette.map { Swatch(name: $0.0, color: $0.1, action: #selector(pick), target: self) }
        well.colorWellStyle = .minimal
        well.toolTip = "自定义文字颜色"
        well.setAccessibilityLabel("自定义文字颜色")
        well.widthAnchor.constraint(equalToConstant: 30).isActive = true
        well.heightAnchor.constraint(equalToConstant: 26).isActive = true
        well.target = self
        well.action = #selector(customColor)
        row("颜色", swatches + [well])

        let reset = NSButton(title: "恢复默认", target: self, action: #selector(reset))
        let footer = NSStackView(views: [NSView(), reset])
        root.addArrangedSubview(footer)
        footer.widthAnchor.constraint(equalTo: root.widthAnchor).isActive = true
        reflect(style)

        // Keep the panel open while the user interacts with the system color picker.
        // Let the titlebar settings button toggle the panel itself without closing and reopening.
        clickMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) {
            [weak self] event in
            if let window = event.window as? TerminalWindow, self?.isVisible == true,
               !window.isSettingsControl(at: event.locationInWindow) {
                self?.close()
            }
            return event
        }
    }

    isolated deinit {
        if let clickMonitor { NSEvent.removeMonitor(clickMonitor) }
    }

    override func close() {
        if well.isActive {
            well.deactivate()
            NSColorPanel.shared.orderOut(nil)
        }
        super.close()
    }

    func reflect(_ value: TextStyle) {
        style = value
        sizeLabel.stringValue = String(style.size)
        slider.integerValue = style.size
        stepper.integerValue = style.size
        if well.color.rgb != style.rgb { well.color = style.color }
        for button in swatches { button.selected = button.tag == style.rgb }
    }

    @objc private func resize(_ control: NSControl) {
        style.size = Int(control.doubleValue.rounded())
        onChange?(style)
    }

    @objc private func pick(_ button: NSButton) {
        style.rgb = button.tag
        onChange?(style)
    }

    @objc private func customColor() {
        guard let rgb = well.color.rgb else { return }
        style.rgb = rgb
        onChange?(style)
    }

    @objc private func reset() {
        style.size = TextStyle.defaultSize
        style.rgb = TextStyle.defaultRGB
        onChange?(style)
    }
}

import Foundation

enum TerminalPreviewLayout {
    static func width(available: CGFloat, preferred: CGFloat?, canvasMinimum: CGFloat) -> CGFloat {
        let desired = max(320, preferred ?? round(available * 0.42))
        return min(desired, max(0, available - canvasMinimum))
    }
}

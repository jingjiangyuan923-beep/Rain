import CoreGraphics

/// Shared dimensions of Rain's project window.
package enum WorkspaceMetrics {
    package static let topBarHeight: CGFloat = 32
    package static let bottomBarHeight: CGFloat = 26
    /// Hairline between panels.
    package static let rule: CGFloat = 1
    /// Width kept free to the right of the sidebar while dragging it wider.
    package static let minimumMainWidth: CGFloat = 530
    /// The editor lays out its contents at least this tall, even when the terminal covers most of it.
    package static let minimumEditorLayoutHeight: CGFloat = 125

    /// Vertical space taken by the top bar, the bottom bar and the rule above it.
    package static var chromeHeight: CGFloat { topBarHeight + bottomBarHeight + rule }
}

/// Frames of the top bar controls, in the bar's flipped coordinates.
package struct ToolbarLayout: Equatable, Sendable {
    package static let buttonSize = CGSize(width: 31, height: 24)
    package static let trailingInset: CGFloat = 14
    package static let buttonSpacing: CGFloat = 6
    /// The folder button grows with its title between these bounds and stays centered.
    package static let folderMinimumWidth: CGFloat = 195
    package static let folderMaximumFraction: CGFloat = 0.4
    /// Room for the folder icon and padding around the title.
    package static let folderPadding: CGFloat = 44

    package let sidebarToggle: CGRect
    package let terminalToggle: CGRect
    package let folder: CGRect

    package init(width: CGFloat, height: CGFloat = WorkspaceMetrics.topBarHeight, folderTitleWidth: CGFloat) {
        let size = Self.buttonSize
        let y = (height - size.height) / 2
        let sidebarX = width - Self.trailingInset - size.width
        sidebarToggle = CGRect(x: sidebarX, y: y, width: size.width, height: size.height)
        terminalToggle = CGRect(x: sidebarX - Self.buttonSpacing - size.width, y: y, width: size.width, height: size.height)
        let folderWidth = min(width * Self.folderMaximumFraction, max(Self.folderMinimumWidth, folderTitleWidth + Self.folderPadding))
        folder = CGRect(x: (width - folderWidth) / 2, y: y, width: folderWidth, height: size.height)
    }
}

/// Frames of the bottom status bar, in the bar's flipped coordinates.
///
/// From left to right: Git or folder icon, project summary, optional stock quotes and the
/// cursor/encoding detail, which keeps a fixed slot at the trailing edge. Widths may come
/// out negative in very narrow windows; `place` clamps them to zero.
package struct StatusBarLayout: Equatable, Sendable {
    package static let icon = CGRect(x: 13, y: 5, width: 16, height: 16)
    package static let textLeading: CGFloat = 36
    package static let textTop: CGFloat = 4
    package static let textHeight: CGFloat = 18
    package static let detailWidth: CGFloat = 306
    package static let trailingInset: CGFloat = 14
    package static let stocksToDetailSpacing: CGFloat = 10
    package static let summaryToStocksSpacing: CGFloat = 13
    package static let summaryToDetailSpacing: CGFloat = 3
    /// The summary and detail keep this much of the bar before quotes get any space.
    package static let reservedWidth: CGFloat = 640

    /// The width offered to the stock strip, which may use less.
    package static func stocksBudget(width: CGFloat) -> CGFloat { width - reservedWidth }

    package let summary: CGRect
    package let stocks: CGRect
    package let detail: CGRect

    package init(width: CGFloat, height: CGFloat = WorkspaceMetrics.bottomBarHeight, stocksWidth: CGFloat) {
        let detailX = width - Self.trailingInset - Self.detailWidth
        detail = CGRect(x: detailX, y: Self.textTop, width: Self.detailWidth, height: Self.textHeight)
        let stocksX = detailX - Self.stocksToDetailSpacing - stocksWidth
        stocks = CGRect(x: stocksX, y: 0, width: stocksWidth, height: height)
        let summaryEnd = stocksWidth > 0 ? stocksX - Self.summaryToStocksSpacing : detailX - Self.summaryToDetailSpacing
        summary = CGRect(x: Self.textLeading, y: Self.textTop, width: summaryEnd - Self.textLeading, height: Self.textHeight)
    }
}

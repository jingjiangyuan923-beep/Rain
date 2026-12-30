import CoreGraphics
import RainKit
import Testing

@Suite struct WorkspaceGeometryTests {
    @Test func toolbarCentersFolderButtonAndClampsWidthBounds() {
        #expect(WorkspaceMetrics.chromeHeight == 59)

        // Short folder names still keep the minimum 195pt pill width.
        let standard = ToolbarLayout(width: 1200, folderTitleWidth: 80)
        #expect(standard.sidebarToggle == CGRect(x: 1155, y: 4, width: 31, height: 24))
        #expect(standard.terminalToggle == CGRect(x: 1118, y: 4, width: 31, height: 24))
        #expect(standard.folder == CGRect(x: 502.5, y: 4, width: 195, height: 24))

        // Medium titles expand by folderPadding (44pt) while staying centered.
        let medium = ToolbarLayout(width: 1200, folderTitleWidth: 216)
        #expect(medium.folder == CGRect(x: 470, y: 4, width: 260, height: 24))

        // Very long titles cap at 40% of the window width so trailing buttons never collide.
        let narrow = ToolbarLayout(width: 800, folderTitleWidth: 500)
        #expect(narrow.folder == CGRect(x: 240, y: 4, width: 320, height: 24))
    }

    @Test func maximizedTerminalFitsTabsAndActionsInOneTitleBar() {
        for count in [3, 4] {
            let toolbar = ToolbarLayout(width: 1470, folderTitleWidth: 110)
            let bar = TerminalBarLayout(width: 1470, tabsWidth: 116, buttonCount: count,
                                        toolbar: toolbar, windowButtonsEnd: 86)
            #expect(TerminalBarLayout.bodyInset(expanded: true) == 0)
            #expect(bar.tabs.minX >= 96)
            #expect(bar.tabs.width == 116)
            #expect(bar.tabs.midY == WorkspaceMetrics.topBarHeight / 2)
            #expect(bar.tabs.maxX < toolbar.folder.minX)
            #expect(bar.showsFolder)
            #expect(bar.buttons.count == count)
            #expect(bar.buttons.allSatisfy {
                $0.minX > toolbar.folder.maxX && $0.maxX < toolbar.sidebarToggle.minX &&
                $0.midY == bar.tabs.midY
            })
        }
    }

    @Test func maximizedTerminalStartsAtLeftEdgeWithoutWindowControls() {
        let toolbar = ToolbarLayout(width: 1470, folderTitleWidth: 110)
        let bar = TerminalBarLayout(width: 1470, tabsWidth: 116, buttonCount: 4, toolbar: toolbar)
        #expect(bar.tabs.minX == 0)
        #expect(bar.tabs.width == 116)
        #expect(bar.showsFolder)

        let windowed = TerminalBarLayout(width: 1470, tabsWidth: 116, buttonCount: 4,
                                         toolbar: toolbar, windowButtonsEnd: 68)
        #expect(windowed.tabs.minX == 78)
        #expect(windowed.buttons == bar.buttons)
    }

    @Test func crowdedTitleBarKeepsWindowControlsAndDragSpaceClear() {
        let toolbar = ToolbarLayout(width: 790, folderTitleWidth: 600)
        let bar = TerminalBarLayout(width: 790, tabsWidth: 1800, buttonCount: 6,
                                    toolbar: toolbar, windowButtonsEnd: 82)
        #expect(!bar.showsFolder)
        #expect(bar.tabs.minX >= 92)
        #expect(bar.tabs.width >= 230)
        #expect(bar.tabs.maxX + 48 <= bar.buttons[0].minX)
        #expect(bar.buttons[5].maxX < toolbar.sidebarToggle.minX)
        #expect(bar.buttons[5].maxY <= WorkspaceMetrics.topBarHeight)
    }

    @Test func dockedTerminalReservesItsOwnRowAndLeavesRoomForHeightDrag() {
        let bar = TerminalBarLayout(width: 530, tabsWidth: 116, buttonCount: 6)
        #expect(TerminalBarLayout.bodyInset(expanded: false) == 31)
        #expect(bar.tabs == CGRect(x: 0, y: 0, width: 116, height: 30))
        #expect(bar.dragArea.minX == bar.tabs.maxX)
        #expect(bar.dragArea.maxX < bar.buttons[0].minX)
        #expect(bar.buttons[5] == CGRect(x: 498, y: 3, width: 24, height: 24))
    }

    @Test func statusBarAllocatesSummaryStocksAndDetailAcrossWindowWidths() {
        #expect(StatusBarLayout.stocksBudget(width: 1200) == 560)
        #expect(StatusBarLayout.stocksBudget(width: 600) == -40)

        // Without stock quotes, summary extends up to 3pt before the trailing detail slot.
        let withoutStocks = StatusBarLayout(width: 1000, stocksWidth: 0)
        #expect(withoutStocks.detail == CGRect(x: 680, y: 4, width: 306, height: 18))
        #expect(withoutStocks.stocks == CGRect(x: 670, y: 0, width: 0, height: 26))
        #expect(withoutStocks.summary == CGRect(x: 36, y: 4, width: 641, height: 18))

        // Active stock quotes sit between summary and detail with 13pt / 10pt margins.
        let withStocks = StatusBarLayout(width: 1200, stocksWidth: 240)
        #expect(withStocks.detail == CGRect(x: 880, y: 4, width: 306, height: 18))
        #expect(withStocks.stocks == CGRect(x: 630, y: 0, width: 240, height: 26))
        #expect(withStocks.summary == CGRect(x: 36, y: 4, width: 581, height: 18))
    }
}

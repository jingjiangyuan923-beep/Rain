import RainKit
import Testing

@Suite struct TerminalNameTests {
    @Test func automaticNameFollowsTheProgram() {
        var name = TerminalName(program: "zsh", number: 2)
        #expect(name.display == "zsh 2")
        name.program = "vim"
        #expect(name.display == "vim 2")
    }

    @Test func customNameIsTrimmedAndSticky() {
        var name = TerminalName(program: "zsh", number: 1)
        name.rename(to: "  构建  ")
        name.program = "cargo"
        #expect(name.display == "构建")
    }

    @Test func blankNameRestoresTheAutomaticOne() {
        var name = TerminalName(program: "zsh", number: 3)
        name.rename(to: "服务")
        name.rename(to: "   ")
        #expect(name.custom == nil)
        #expect(name.display == "zsh 3")
    }
}

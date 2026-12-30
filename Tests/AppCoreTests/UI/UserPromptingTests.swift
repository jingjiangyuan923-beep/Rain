@testable import AppCore
import Testing

@MainActor private final class ScriptedPrompter: UserPrompting {
    var nextChoice = 0
    var nextText: String?
    private(set) var asked: [(message: String, choices: [String])] = []

    func choose(_ message: String, detail: String, choices: [String]) -> Int {
        asked.append((message, choices))
        return nextChoice
    }

    func askText(_ message: String, detail: String, initial: String, confirm: String, placeholder: String?) -> String? {
        asked.append((message, [confirm]))
        return nextText
    }
}

/// Serialized: the suite swaps the process-wide prompter.
@Suite(.serialized) @MainActor struct UserPromptingTests {
    private func withPrompter(_ body: (ScriptedPrompter) -> Void) {
        let saved = Alerts.prompter
        let scripted = ScriptedPrompter()
        Alerts.prompter = scripted
        defer { Alerts.prompter = saved }
        body(scripted)
    }

    @Test func confirmPutsCancelFirstAndMapsTheActionIndex() {
        withPrompter { prompter in
            prompter.nextChoice = 1
            let accepted = Alerts.confirm("关闭？", detail: "", action: "关闭")
            prompter.nextChoice = 0
            let declined = Alerts.confirm("关闭？", detail: "", action: "关闭", cancel: "继续")
            #expect(accepted)
            #expect(!declined)
            #expect(prompter.asked.map(\.choices) == [["取消", "关闭"], ["继续", "关闭"]])
        }
    }

    @Test func askTextForwardsTheAnswer() {
        withPrompter { prompter in
            prompter.nextText = "新名称"
            let answer = Alerts.askText("重命名", detail: "", initial: "旧", confirm: "确定")
            prompter.nextText = nil
            let cancelled = Alerts.askText("重命名", detail: "", initial: "旧", confirm: "确定")
            #expect(answer == "新名称")
            #expect(cancelled == nil)
        }
    }
}

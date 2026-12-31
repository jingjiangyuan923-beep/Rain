@testable import Line
import Testing

@Suite struct ShellConfigurationTests {
    @Test func keepsLoginSettingsAndOnlyPassesSelectedVariables() {
        let env = ["PATH": "/bin:/opt/homebrew/bin", "SHELL": "/bin/sh", "SSH_AUTH_SOCK": "/agent",
                   "LANG": "zh_CN.UTF-8", "ZDOTDIR": "/config", "UNRELATED": "value"]
        let config = ShellConfiguration(shell: "/bin/zsh", environment: env, home: "/home", user: "test")
        #expect(config.variables["SHELL"] == config.shell)
        #expect(config.variables["PATH"] == "/bin:/opt/homebrew/bin:/usr/local/bin")
        #expect(config.variables["HOME"] == "/home")
        #expect(config.variables["USER"] == config.variables["LOGNAME"])
        #expect(config.variables["LANG"] == "zh_CN.UTF-8")
        #expect(config.variables["SSH_AUTH_SOCK"] == "/agent")
        #expect(config.variables["ZDOTDIR"] == "/config")
        #expect(config.variables["UNRELATED"] == nil)
    }

    @Test func finderLaunchGetsDefaultLocaleAndSearchPath() {
        let config = ShellConfiguration(shell: "/bin/zsh", environment: [:], home: "/home", user: "test")
        #expect(config.variables["LANG"] == "en_US.UTF-8")
        #expect(config.variables["PATH"] == "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin")
    }
}

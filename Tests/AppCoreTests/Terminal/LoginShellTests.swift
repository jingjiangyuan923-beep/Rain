import AppCore
import Testing

@Suite struct LoginShellTests {
    @Test func prefersExecutableAccountShellThenEnvironmentThenFallback() {
        let executables: Set<String> = ["/opt/homebrew/bin/fish", "/bin/bash", "/bin/zsh"]
        let isExec: (String) -> Bool = { executables.contains($0) }

        #expect(
            LoginShell.resolve(
                accountShell: "/opt/homebrew/bin/fish",
                environment: ["SHELL": "/bin/bash"],
                isExecutable: isExec
            ) == "/opt/homebrew/bin/fish"
        )

        // Uninstalled account shell falls back to executable environment SHELL.
        #expect(
            LoginShell.resolve(
                accountShell: "/usr/local/bin/nu",
                environment: ["SHELL": "/bin/bash"],
                isExecutable: isExec
            ) == "/bin/bash"
        )

        // Relative paths, control characters, or non-executable values fall back to /bin/zsh.
        #expect(
            LoginShell.resolve(
                accountShell: "zsh",
                environment: ["SHELL": "/opt/homebrew/bin/fish\n\u{0007}"],
                isExecutable: isExec
            ) == LoginShell.fallback
        )
        #expect(
            LoginShell.resolve(
                accountShell: nil,
                environment: ["SHELL": "/missing/shell"],
                isExecutable: isExec
            ) == "/bin/zsh"
        )
    }

    @Test func extractsShortDisplayNameFromShellPathsAndLoginArgv() {
        #expect(LoginShell.displayName(for: "/bin/zsh") == "zsh")
        #expect(LoginShell.displayName(for: "/opt/homebrew/bin/fish") == "fish")
        #expect(LoginShell.displayName(for: "/bin/bash") == "bash")
        #expect(LoginShell.displayName(for: "-zsh") == "zsh")
        #expect(LoginShell.displayName(for: "  ") == "zsh")
        #expect(LoginShell.displayName(for: "/") == "zsh")
    }
}

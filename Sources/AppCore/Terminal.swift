import AppKit
import SwiftTerm

package extension LocalProcessTerminalView {
    // Each app chooses the shell and inherited environment. Keep PTY setup consistent.
    func startLoginShell(_ shell: String, directory: String, program: String, environment: [String: String]) {
        var env = environment
        env["TERM"] = "xterm-256color"
        env["COLORTERM"] = "truecolor"
        env["TERM_PROGRAM"] = program
        env["LANG"] = env["LANG"] ?? "en_US.UTF-8"
        env["PWD"] = directory
        adaptRenderingToOutput()
        startProcess(executable: shell, args: ["-l"], environment: env.map { "\($0)=\($1)" },
                     currentDirectory: directory)
    }

    var foregroundProcessGroup: pid_t? {
        guard process.running, case .success(let fd?) = process.duplicatePrimaryDescriptor() else { return nil }
        defer { Darwin.close(fd) }
        let group = tcgetpgrp(fd)
        return group > 0 ? group : nil
    }
}

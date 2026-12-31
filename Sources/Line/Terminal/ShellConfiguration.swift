import AppCore

struct ShellConfiguration: Sendable {
    let shell: String
    let variables: [String: String]

    init(shell: String, environment: [String: String], home: String, user: String) {
        self.shell = shell
        var values = [
            "HOME": home, "USER": user, "LOGNAME": user,
            "SHELL": shell, "PATH": ShellPath.merged(environment["PATH"]),
            "LANG": environment["LANG"] ?? "en_US.UTF-8"
        ]
        for key in ["TMPDIR", "SSH_AUTH_SOCK", "LC_CTYPE", "LANGUAGE", "XDG_CONFIG_HOME", "ZDOTDIR"] {
            values[key] = environment[key]
        }
        variables = values
    }
}

import CoreServices
import Foundation
import RainKit
import Testing

@Suite struct GitTrackerTests {
    @Test func unusedRootsRetainsProjectSubrepositoriesAndOpenDocuments() {
        let roots = [
            "/work",
            "/work/app/vendor/subrepo",
            "/work/app-other",
            "/external/notes-repo",
            "/external/orphan-repo"
        ]

        let unused = GitTracker.unusedRoots(
            roots,
            project: "/work/app",
            documents: ["/external/notes-repo/docs/todo.md"]
        )
        // /work contains the project; /work/app/vendor/subrepo lies inside it;
        // /external/notes-repo owns an open document; sibling /work/app-other and /external/orphan-repo do not.
        #expect(unused == ["/external/orphan-repo", "/work/app-other"])

        // Closing the external document releases its repository as well.
        let afterClose = GitTracker.unusedRoots(roots, project: "/work/app", documents: [])
        #expect(afterClose == ["/external/notes-repo", "/external/orphan-repo", "/work/app-other"])

        // Without an open project, only repositories backing open documents remain.
        let noProject = GitTracker.unusedRoots(roots, project: nil, documents: ["/work/app/main.swift"])
        #expect(noProject == ["/external/notes-repo", "/external/orphan-repo", "/work/app-other", "/work/app/vendor/subrepo"])
    }

    @Test func statusCommandUsesSideEffectFreeFlagsAndLiteralPathspecs() {
        let root = URL(fileURLWithPath: "/work/repo", isDirectory: true)
        let args = GitCommand.statusArguments(root: root, paths: [":(glob)**/*.swift", "a b.txt"])

        #expect(args.contains("--no-optional-locks"))
        #expect(args.contains("--literal-pathspecs"))
        #expect(args.contains("core.fsmonitor=false"))
        #expect(args.contains("core.hooksPath=/dev/null"))
        #expect(args.suffix(3) == ["--", ":(glob)**/*.swift", "a b.txt"])

        let env = GitCommand.environment(home: "/Users/tester")
        #expect(env["HOME"] == "/Users/tester")
        #expect(env["LC_ALL"] == "C")
        #expect(env["GIT_TERMINAL_PROMPT"] == "0")
        #expect(env["GIT_NO_LAZY_FETCH"] == "1")
        #expect(env["PATH"] == "/usr/bin:/bin:/usr/sbin:/sbin")
    }

    @Test func statusReadHandlesOutputFailureAndTimeoutViaInjectedRunner() {
        let root = URL(fileURLWithPath: "/repo", isDirectory: true)
        let payload = Data("## main\0 M file.swift\0".utf8)

        let parsed = GitStatus.read(at: root, paths: ["file.swift"]) { url, paths in
            #expect(url == root)
            #expect(paths == ["file.swift"])
            return .output(payload)
        }
        #expect(parsed?.branch == "main")
        #expect(parsed?.count == 1)

        #expect(GitStatus.read(at: root, runner: { _, _ in .failed }) == nil)
        #expect(GitStatus.read(at: root, runner: { _, _ in .timedOut }) == nil)
    }

    @Test func eventClassifierSeparatesIgnoredLockIncrementalAndFullRefreshes() {
        let root = URL(fileURLWithPath: "/repo", isDirectory: true)
        let status = GitStatus(data: Data("## main\0!! build\0".utf8), root: root)
        let fileFlag = FSEventStreamEventFlags(kFSEventStreamEventFlagItemModified)
        let dirFlag = FSEventStreamEventFlags(kFSEventStreamEventFlagItemIsDir)
        let rescanFlag = FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs)

        // Lock files, loose objects, and ignored paths require no git invocation.
        let ignoredEvents = GitRepository.classifyEvents(
            paths: ["/repo/.git/index.lock", "/repo/.git/objects/aa/bb", "/repo/build/out.o"],
            flags: [fileFlag, fileFlag, fileFlag],
            rootPath: "/repo",
            status: status
        )
        #expect(ignoredEvents == .none)

        // Ordinary files (including /private-prefixed paths) refresh incrementally.
        let incremental = GitRepository.classifyEvents(
            paths: ["/repo/Sources/A.swift", "/private/repo/Sources/B.swift"],
            flags: [fileFlag, fileFlag],
            rootPath: "/repo",
            status: status
        )
        #expect(incremental == .incremental(["Sources/A.swift", "Sources/B.swift"]))

        // .gitignore, .git refs, folder events, rescan flags, or missing initial status trigger full scans.
        #expect(GitRepository.classifyEvents(paths: ["/repo/.gitignore"], flags: [fileFlag], rootPath: "/repo", status: status) == .full)
        #expect(GitRepository.classifyEvents(paths: ["/repo/.git/HEAD"], flags: [fileFlag], rootPath: "/repo", status: status) == .full)
        #expect(GitRepository.classifyEvents(paths: ["/repo/Sources"], flags: [dirFlag], rootPath: "/repo", status: status) == .full)
        #expect(GitRepository.classifyEvents(paths: ["/repo/a.swift"], flags: [rescanFlag], rootPath: "/repo", status: status) == .full)
        #expect(GitRepository.classifyEvents(paths: ["/repo/a.swift"], flags: [fileFlag], rootPath: "/repo", status: nil) == .full)
    }
}

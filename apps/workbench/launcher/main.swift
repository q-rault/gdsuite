import AppKit

final class Launcher: NSObject, NSApplicationDelegate {
    private let process = Process()
    private var progressWindow: NSWindow?
    private var logTimer: Timer?
    private var pendingLog = ""
    private let executable: URL
    private let environment: [String: String]

    override init() {
        let home = FileManager.default.homeDirectoryForCurrentUser
        let config = Bundle.main.object(forInfoDictionaryKey: "WorkbenchOpenScript") as? String
        // The app of package.sh has its own open.sh, next to the compiled editor.
        let packaged = Bundle.main.resourceURL?.appendingPathComponent("workbench/open.sh")
        executable = config.map { URL(fileURLWithPath: $0) }
            ?? packaged.flatMap { FileManager.default.isExecutableFile(atPath: $0.path) ? $0 : nil }
            ?? home.appendingPathComponent("Projects/gdsuite/apps/workbench/open.sh")
        var environment = ProcessInfo.processInfo.environment
        environment["PATH"] = home.appendingPathComponent(".cargo/bin").path
            + ":/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        if environment["WORKBENCH_CACHE"] == nil {
            environment["WORKBENCH_CACHE"] = home.appendingPathComponent("Library/Caches/GDSuite Workbench").path
        }
        self.environment = environment
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Without a scene, open.sh shows the window of projects.
        let arguments = CommandLine.arguments.dropFirst().filter { !$0.hasPrefix("-psn_") }

        do {
            try launch(Array(arguments))
        } catch {
            fail(error.localizedDescription)
        }
    }

    private func launch(_ arguments: [String]) throws {
        let manager = FileManager.default
        let logs = manager.homeDirectoryForCurrentUser.appendingPathComponent("Library/Logs/GDSuite Workbench")
        try manager.createDirectory(at: logs, withIntermediateDirectories: true)
        let log = logs.appendingPathComponent("launch.\(UUID().uuidString).log")
        guard manager.createFile(atPath: log.path, contents: nil, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        let writer = try FileHandle(forWritingTo: log)
        let reader = try FileHandle(forReadingFrom: log)
        process.executableURL = executable
        process.arguments = arguments
        process.environment = environment
        process.standardOutput = writer
        process.standardError = writer
        process.terminationHandler = { process in
            let status = process.terminationStatus
            DispatchQueue.main.async { [weak self] in
                self?.hideProgress()
                if status == 0 {
                    NSApp.terminate(nil)
                } else {
                    self?.fail("Le lancement s’est arrêté avant de se terminer.", log: log)
                }
            }
        }
        try process.run()
        try writer.close()
        showProgress()
        logTimer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            guard let self, let chunk = try? reader.read(upToCount: 65536), !chunk.isEmpty else { return }
            self.pendingLog += String(decoding: chunk, as: UTF8.self)
            if self.pendingLog.contains("WORKBENCH FIRST FRAME") || self.pendingLog.contains("WORKBENCH WINDOW READY") {
                self.hideProgress()
            } else {
                self.pendingLog = String(self.pendingLog.suffix(64))
            }
        }
    }

    private func showProgress() {
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 360, height: 92),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.title = "GDSuite Workbench"
        let label = NSTextField(labelWithString: "Préparation de GDSuite Workbench…")
        label.frame = NSRect(x: 20, y: 54, width: 320, height: 20)
        let bar = NSProgressIndicator(frame: NSRect(x: 20, y: 28, width: 320, height: 16))
        bar.isIndeterminate = true
        bar.startAnimation(nil)
        window.contentView?.addSubview(label)
        window.contentView?.addSubview(bar)
        window.center()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        progressWindow = window
    }

    private func hideProgress() {
        logTimer?.invalidate()
        logTimer = nil
        progressWindow?.orderOut(nil)
        progressWindow = nil
    }

    private func fail(_ message: String, log: URL? = nil) {
        let alert = NSAlert()
        alert.messageText = "Impossible d’ouvrir GDSuite Workbench"
        alert.informativeText = message
        alert.addButton(withTitle: "Fermer")
        if log != nil { alert.addButton(withTitle: "Voir le journal") }
        NSApp.activate(ignoringOtherApps: true)
        if alert.runModal() == .alertSecondButtonReturn, let log {
            NSWorkspace.shared.open(log)
        }
        NSApp.terminate(nil)
    }
}

let app = NSApplication.shared
let launcher = Launcher()
app.setActivationPolicy(.accessory)
app.delegate = launcher
app.run()

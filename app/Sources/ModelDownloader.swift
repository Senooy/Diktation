// Téléchargement vérifié (taille exacte + SHA-256 via CryptoKit pour Cohere 2,
// et extraction tar.bz2 / installation directe pour les modèles d'intervenants).
//
// Tout l'état observable vit strictement sur @MainActor (zéro data race, zéro
// DispatchQueue.main.sync). Les opérations disque et empreintes SHA-256 tournent
// hors du fil principal sur des snapshots immuables (Sendable).

import AppKit
import CryptoKit
import Foundation

@MainActor
final class ModelDownloader: ObservableObject {
    static let shared = ModelDownloader()

    enum Phase: Equatable {
        case idle
        case downloading
        case verifying
        case done
        case failed(String)
        case cancelled

        var isActive: Bool { self == .downloading || self == .verifying }
    }

    @Published private(set) var model: CatalogModel?
    @Published private(set) var phase: Phase = .idle
    @Published private(set) var received: Int64 = 0
    @Published private(set) var total: Int64 = 0
    @Published private(set) var speed: Double = 0
    @Published private(set) var eta: TimeInterval?

    var progress: Double { total > 0 ? min(1, Double(received) / Double(total)) : 0 }
    var isActive: Bool { phase.isActive }

    private var task: URLSessionDownloadTask?
    private var resumeData: Data?
    private var installDir: URL?
    private var cancelling = false
    private var resumedAttempt = false
    private var fileIndex = 0
    private var doneBytes: Int64 = 0
    private var samples: [(Date, Int64)] = []
    private var lastPublish = Date.distantPast
    private var smoothedEta: Double?

    private let margin: Int64 = 200_000_000
    private let delegateProxy = DownloadDelegateProxy()
    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.default
        config.timeoutIntervalForRequest = 60
        config.waitsForConnectivity = false
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 1
        queue.name = "dev.local.diktation.download"
        return URLSession(configuration: config, delegate: delegateProxy, delegateQueue: queue)
    }()

    private init() {
        delegateProxy.owner = self
    }

    // MARK: - Commandes

    func start(_ model: CatalogModel, into dir: String) {
        guard !isActive, !model.files.isEmpty else { return }
        let dirURL = URL(fileURLWithPath: dir, isDirectory: true)
        if self.model?.file != model.file { resumeData = nil }
        self.model = model
        installDir = dirURL
        received = 0
        total = model.bytes
        speed = 0
        eta = nil
        samples = []
        smoothedEta = nil
        cancelling = false

        do {
            try FileManager.default.createDirectory(at: dirURL, withIntermediateDirectories: true)
        } catch {
            phase = .failed(tr("Impossible de créer le dossier des modèles : \(error.localizedDescription)",
                               "Could not create the models folder: \(error.localizedDescription)"))
            return
        }

        // Reprend après les fichiers déjà téléchargés et vérifiés dans le staging.
        fileIndex = 0
        doneBytes = 0
        let staging = Self.staging(model, in: dirURL)
        while fileIndex < model.files.count,
              Self.size(of: staging.appendingPathComponent(model.files[fileIndex].name)) == model.files[fileIndex].bytes {
            doneBytes += model.files[fileIndex].bytes
            fileIndex += 1
        }
        received = doneBytes
        let remaining = max(0, model.bytes - doneBytes)
        let needed = (model.archive ? remaining * 3 : remaining) + margin
        if let free = freeSpace(at: dirURL), free < needed {
            phase = .failed(tr("Espace disque insuffisant : \(Self.format(bytes: needed)) nécessaires, \(Self.format(bytes: free)) disponibles.",
                               "Not enough disk space: \(Self.format(bytes: needed)) needed, \(Self.format(bytes: free)) available."))
            return
        }

        phase = .downloading
        if fileIndex == model.files.count {
            finalizeModel(model, dir: dirURL)
            return
        }
        startCurrentFile(model)
    }

    func retry() {
        guard let model, let dir = installDir?.path else { return }
        start(model, into: dir)
    }

    func cancel() {
        guard phase == .downloading, let task else { return }
        cancelling = true
        task.cancel { [weak self] data in
            Task { @MainActor in
                guard let self else { return }
                self.resumeData = data
                self.task = nil
                self.speed = 0
                self.eta = nil
                self.cancelling = false
                self.phase = .cancelled
            }
        }
    }

    func reset() {
        guard !isActive else { return }
        phase = .idle
        model = nil
        received = 0
        total = 0
        speed = 0
        eta = nil
        resumeData = nil
    }

    // MARK: - Téléchargement fichier par fichier

    private func startCurrentFile(_ model: CatalogModel) {
        let file = model.files[fileIndex]
        guard let url = URL(string: file.url), let installDir else {
            phase = .failed(tr("Adresse de téléchargement invalide.", "Invalid download address."))
            return
        }
        delegateProxy.setContext(DownloadContext(model: model, file: file, installDir: installDir))
        let t: URLSessionDownloadTask
        if let data = resumeData {
            resumedAttempt = true
            resumeData = nil
            t = session.downloadTask(withResumeData: data)
        } else {
            resumedAttempt = false
            var request = URLRequest(url: url)
            let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.3"
            request.setValue("Diktation/\(version) (macOS)", forHTTPHeaderField: "User-Agent")
            t = session.downloadTask(with: request)
        }
        task = t
        t.resume()
    }

    fileprivate func onProgress(bytesWrittenInFile: Int64) {
        guard phase == .downloading else { return }
        let now = Date()
        let overall = doneBytes + bytesWrittenInFile
        samples.append((now, overall))
        samples.removeAll { now.timeIntervalSince($0.0) > 3 }
        guard now.timeIntervalSince(lastPublish) > 0.15 else { return }
        lastPublish = now

        var rate: Double = 0
        if let first = samples.first, now.timeIntervalSince(first.0) > 0.4 {
            rate = Double(overall - first.1) / now.timeIntervalSince(first.0)
        }
        var remaining: Double?
        if rate > 1, total > overall {
            let raw = Double(total - overall) / rate
            smoothedEta = smoothedEta.map { $0 * 0.7 + raw * 0.3 } ?? raw
            remaining = smoothedEta
        }
        received = overall
        speed = rate
        eta = remaining
    }

    fileprivate func onResumed(fileOffset: Int64) {
        guard phase == .downloading else { return }
        received = doneBytes + fileOffset
    }

    fileprivate func onFileInstalled(_ result: Result<Int64, InstallError>) {
        guard let model, let dir = installDir else { return }
        switch result {
        case .success(let fileBytes):
            doneBytes += fileBytes
            fileIndex += 1
            received = doneBytes
            resumeData = nil
            resumedAttempt = false
            if fileIndex < model.files.count {
                if phase == .downloading {
                    startCurrentFile(model)
                }
            } else {
                finalizeModel(model, dir: dir)
            }
        case .failure(let err):
            task = nil
            speed = 0
            eta = nil
            phase = .failed(err.message)
        }
    }

    fileprivate func onError(_ error: NSError, resumeData data: Data?) {
        task = nil
        speed = 0
        eta = nil
        if cancelling {
            cancelling = false
            return
        }
        if let data { self.resumeData = data }
        if resumedAttempt, data == nil, let model, let dir = installDir?.path {
            resumedAttempt = false
            phase = .idle
            start(model, into: dir)
            return
        }
        let message: String
        switch error.code {
        case NSURLErrorNotConnectedToInternet, NSURLErrorNetworkConnectionLost, NSURLErrorCannotFindHost,
             NSURLErrorCannotConnectToHost, NSURLErrorDNSLookupFailed, NSURLErrorTimedOut:
            message = tr("Connexion interrompue. Vérifiez votre accès à Internet, puis reprenez.",
                         "Connection lost. Check your Internet access, then resume.")
        default:
            message = error.localizedDescription
        }
        phase = .failed(message)
    }

    private func finalizeModel(_ model: CatalogModel, dir: URL) {
        phase = .verifying
        Task.detached(priority: .userInitiated) {
            let result = Self.verifyAndPromote(model: model, dir: dir)
            await MainActor.run {
                self.task = nil
                self.speed = 0
                self.eta = nil
                switch result {
                case .success:
                    self.received = model.bytes
                    self.total = model.bytes
                    self.resumeData = nil
                    self.phase = .done
                    let core = CoreModel.shared
                    if model.engine == "diarization" {
                        core.send("refresh_models")
                    } else if core.state.prefs.model == model.file {
                        core.send("reload_model")
                    } else {
                        core.setPref("model", model.file)
                    }
                case .failure(let err):
                    self.phase = .failed(err.message)
                }
            }
        }
    }

    // MARK: - Opérations disque & vérification (nonisolated, hors fil principal)

    nonisolated private static func staging(_ model: CatalogModel, in dir: URL) -> URL {
        dir.appendingPathComponent(".download-\(model.file)", isDirectory: true)
    }

    nonisolated private static func size(of url: URL) -> Int64 {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber)?.int64Value ?? -1
    }

    nonisolated private static func sha256(of url: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hasher = SHA256()
        while true {
            let chunk = try handle.read(upToCount: 4 * 1024 * 1024) ?? Data()
            if chunk.isEmpty { break }
            hasher.update(data: chunk)
        }
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }

    nonisolated fileprivate static func stageFile(from location: URL, response: URLResponse?, ctx: DownloadContext) -> Result<Int64, InstallError> {
        let fm = FileManager.default
        let stagingDir = staging(ctx.model, in: ctx.installDir)
        let dest = stagingDir.appendingPathComponent(ctx.file.name)
        do {
            if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                throw InstallError(tr("Le serveur a répondu \(http.statusCode).", "The server answered \(http.statusCode)."))
            }
            try fm.createDirectory(at: stagingDir, withIntermediateDirectories: true)
            try? fm.removeItem(at: dest)
            try fm.moveItem(at: location, to: dest)
            let actual = size(of: dest)
            guard actual == ctx.file.bytes else {
                try? fm.removeItem(at: dest)
                throw InstallError(tr("Fichier incomplet (\(format(bytes: max(0, actual))) sur \(format(bytes: ctx.file.bytes))).",
                                      "Incomplete file (\(format(bytes: max(0, actual))) of \(format(bytes: ctx.file.bytes)))."))
            }
            try? fm.setAttributes([.posixPermissions: 0o644], ofItemAtPath: dest.path)
            return .success(ctx.file.bytes)
        } catch let e as InstallError {
            return .failure(e)
        } catch {
            return .failure(InstallError(error.localizedDescription))
        }
    }

    nonisolated private static func verifyAndPromote(model: CatalogModel, dir: URL) -> Result<Void, InstallError> {
        let fm = FileManager.default
        let stagingDir = staging(model, in: dir)
        do {
            for f in model.files {
                let path = stagingDir.appendingPathComponent(f.name)
                guard size(of: path) == f.bytes else {
                    throw InstallError(tr("Fichier manquant ou incomplet : \(f.name).", "Missing or incomplete file: \(f.name)."))
                }
                if !f.sha256.isEmpty {
                    let digest = try sha256(of: path)
                    guard digest == f.sha256 else {
                        try? fm.removeItem(at: path)
                        throw InstallError(tr("Fichier corrompu (empreinte invalide) : \(f.name).",
                                              "Corrupted file (checksum mismatch): \(f.name)."))
                    }
                }
            }
            if model.archive, let first = model.files.first {
                let archive = stagingDir.appendingPathComponent(first.name)
                try extract(archive: archive, into: dir, dir: model.archive_dir)
                try? fm.removeItem(at: stagingDir)
            } else if model.engine == "diarization", let first = model.files.first {
                let staged = stagingDir.appendingPathComponent(first.name)
                let final = dir.appendingPathComponent(model.file)
                if fm.fileExists(atPath: final.path) { try fm.removeItem(at: final) }
                try fm.moveItem(at: staged, to: final)
                try? fm.setAttributes([.posixPermissions: 0o644], ofItemAtPath: final.path)
                try? fm.removeItem(at: stagingDir)
            } else {
                let final = dir.appendingPathComponent(model.archive_dir)
                if fm.fileExists(atPath: final.path) { try fm.removeItem(at: final) }
                try fm.moveItem(at: stagingDir, to: final)
                fm.createFile(atPath: final.appendingPathComponent(".diktation-complete").path, contents: Data())
            }
            return .success(())
        } catch let e as InstallError {
            return .failure(e)
        } catch {
            return .failure(InstallError(error.localizedDescription))
        }
    }

    nonisolated private static func extract(archive: URL, into dir: URL, dir name: String) throws {
        let fm = FileManager.default
        let extractDir = dir.appendingPathComponent(".extract-\(name)")
        try? fm.removeItem(at: extractDir)
        try fm.createDirectory(at: extractDir, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: extractDir) }
        let tar = Process()
        tar.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
        tar.arguments = ["-xjf", archive.path, "-C", extractDir.path]
        tar.standardOutput = FileHandle.nullDevice
        tar.standardError = FileHandle.nullDevice
        try tar.run()
        tar.waitUntilExit()
        let extracted = extractDir.appendingPathComponent(name)
        guard tar.terminationStatus == 0, fm.fileExists(atPath: extracted.path) else {
            throw InstallError(tr("Archive illisible ou incomplète.", "Unreadable or incomplete archive."))
        }
        try? fm.removeItem(at: extracted.appendingPathComponent("test_wavs"))
        let final = dir.appendingPathComponent(name)
        if fm.fileExists(atPath: final.path) { try fm.removeItem(at: final) }
        try fm.moveItem(at: extracted, to: final)
        fm.createFile(atPath: final.appendingPathComponent(".diktation-complete").path, contents: Data())
    }

    private func freeSpace(at url: URL) -> Int64? {
        let values = try? url.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage
    }

    // MARK: - Formatage

    nonisolated static func format(bytes: Int64) -> String {
        let locale = L10n.locale
        if bytes >= 1_000_000_000 {
            let v = Double(bytes) / 1_000_000_000
            return v.formatted(.number.locale(locale).precision(.fractionLength(0...2))) + tr(" Go", " GB")
        }
        let v = Double(bytes) / 1_000_000
        return v.formatted(.number.locale(locale).precision(.fractionLength(0))) + tr(" Mo", " MB")
    }

    nonisolated static func format(speed: Double) -> String {
        let v = speed / 1_000_000
        return v.formatted(.number.locale(L10n.locale).precision(.fractionLength(0...1))) + tr(" Mo/s", " MB/s")
    }

    nonisolated static func format(eta: TimeInterval) -> String {
        if eta < 60 {
            let s = max(1, Int(eta.rounded()))
            return tr("\(s) s restantes", "\(s) s left")
        }
        let m = Int((eta / 60).rounded())
        if m < 60 { return tr("environ \(m) min restantes", "about \(m) min left") }
        let h = Int((eta / 3600).rounded())
        return tr("environ \(h) h restantes", "about \(h) h left")
    }
}

struct DownloadContext: Sendable {
    let model: CatalogModel
    let file: CatalogModel.File
    let installDir: URL
}

struct InstallError: Error, Sendable {
    let message: String
    init(_ message: String) { self.message = message }
}

/// Délégué URLSession isolé par un verrou léger : aucune mutation partagée avec @MainActor.
private final class DownloadDelegateProxy: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    weak var owner: ModelDownloader?
    private let lock = NSLock()
    private var context: DownloadContext?

    func setContext(_ ctx: DownloadContext) {
        lock.lock()
        context = ctx
        lock.unlock()
    }

    private func currentContext() -> DownloadContext? {
        lock.lock()
        defer { lock.unlock() }
        return context
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        Task { @MainActor [weak owner] in
            owner?.onProgress(bytesWrittenInFile: totalBytesWritten)
        }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didResumeAtOffset fileOffset: Int64,
                    expectedTotalBytes: Int64) {
        Task { @MainActor [weak owner] in
            owner?.onResumed(fileOffset: fileOffset)
        }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let ctx = currentContext() else { return }
        let result = ModelDownloader.stageFile(from: location, response: downloadTask.response, ctx: ctx)
        Task { @MainActor [weak owner] in
            owner?.onFileInstalled(result)
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let error else { return }
        let ns = error as NSError
        let data = ns.userInfo[NSURLSessionDownloadTaskResumeData] as? Data
        Task { @MainActor [weak owner] in
            owner?.onError(ns, resumeData: data)
        }
    }
}

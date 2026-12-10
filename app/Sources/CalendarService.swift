// Synchronisation Calendrier « À venir » :
// 1. Apple Calendar local via EventKit (couvre iCloud, Google et Exchange déjà configurés dans macOS)
// 2. Flux iCal privés Google Agenda (.ics, RFC 5545 avec dépliage de lignes, fuseaux horaires et récurrence hebdomadaire/quotidienne).

import EventKit
import Foundation
import SwiftUI

struct CalendarEventItem: Identifiable, Equatable, Sendable {
    let id: String
    let title: String
    let startDate: Date
    let endDate: Date
    let calendarName: String
    let colorHex: String
    let attendees: [String]
    let location: String
    let meetingURL: String?
    let source: String // "apple" or "google"

    var isHappeningNow: Bool {
        let now = Date()
        return startDate <= now && endDate >= now
    }

    var dayNumber: String {
        let f = DateFormatter()
        f.dateFormat = "d"
        return f.string(from: startDate)
    }

    var monthName: String {
        startDate.formatted(.dateTime.month(.wide).locale(L10n.locale)).capitalized
    }

    var weekdayShort: String {
        startDate.formatted(.dateTime.weekday(.abbreviated).locale(L10n.locale)).capitalized
    }

    var timeRange: String {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return "\(f.string(from: startDate)) – \(f.string(from: endDate))"
    }
}

@MainActor
final class CalendarService: ObservableObject {
    static let shared = CalendarService()

    @Published private(set) var events: [CalendarEventItem] = []
    @Published private(set) var appleStatus: EKAuthorizationStatus = EKEventStore.authorizationStatus(for: .event)
    @Published private(set) var loading = false
    @Published private(set) var error: String?

    private let store = EKEventStore()
    private var refreshTimer: Timer?

    private init() {
        refreshTimer = Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.refresh()
            }
        }
        NotificationCenter.default.addObserver(
            forName: NSApplication.didBecomeActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in self?.refresh() }
        }
        NotificationCenter.default.addObserver(
            forName: .EKEventStoreChanged,
            object: store,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor [weak self] in self?.refresh() }
        }
    }

    var appleAuthorized: Bool {
        appleStatus == .fullAccess
    }

    func openCalendarPrivacySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars") {
            NSWorkspace.shared.open(url)
        }
    }

    func requestAppleAccess() {
        appleStatus = EKEventStore.authorizationStatus(for: .event)
        if appleStatus == .denied || appleStatus == .restricted {
            openCalendarPrivacySettings()
            return
        }
        Task {
            do {
                let granted = try await store.requestFullAccessToEvents()
                appleStatus = EKEventStore.authorizationStatus(for: .event)
                if granted {
                    store.reset()
                    error = nil
                    refresh()
                } else {
                    openCalendarPrivacySettings()
                }
            } catch {
                appleStatus = EKEventStore.authorizationStatus(for: .event)
                self.error = error.localizedDescription
                openCalendarPrivacySettings()
            }
        }
    }

    func refresh() {
        let prefs = CoreModel.shared.state.prefs
        let useApple = prefs.apple_calendar_enabled
        let icsURLs = prefs.google_calendar_ics
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { $0.hasPrefix("https://") || $0.hasPrefix("http://") }

        appleStatus = EKEventStore.authorizationStatus(for: .event)
        loading = true
        error = nil

        let appleEvents: [CalendarEventItem] = (useApple && appleAuthorized) ? loadAppleEvents() : []

        Task.detached(priority: .utility) {
            var googleEvents: [CalendarEventItem] = []
            var fetchError: String?
            for rawURL in icsURLs {
                guard let url = URL(string: rawURL) else { continue }
                do {
                    let parsed = try await Self.fetchICS(url: url)
                    googleEvents.append(contentsOf: parsed)
                } catch {
                    fetchError = tr("Google Agenda : \(error.localizedDescription)", "Google Calendar: \(error.localizedDescription)")
                }
            }
            let merged = Self.mergeAndSort(appleEvents + googleEvents)
            let finalError = fetchError
            await MainActor.run {
                self.events = merged
                self.error = finalError
                self.loading = false
            }
        }
    }

    private func loadAppleEvents() -> [CalendarEventItem] {
        let start = Date().addingTimeInterval(-15 * 60)
        let end = Date().addingTimeInterval(14 * 24 * 3600)
        let pred = store.predicateForEvents(withStart: start, end: end, calendars: nil)
        let raw = store.events(matching: pred).filter { !$0.isAllDay }
        return raw.map { ev in
            let attendees = (ev.attendees ?? []).compactMap { a -> String? in
                let name = a.name?.trimmingCharacters(in: .whitespacesAndNewlines)
                return (name?.isEmpty == false) ? name : nil
            }
            let hex = Self.hexString(from: ev.calendar?.cgColor) ?? "#7BA4FF"
            let url = ev.url?.absoluteString ?? Self.extractMeetingURL(from: "\(ev.location ?? "") \(ev.notes ?? "")")
            let uid = ev.eventIdentifier ?? "\(ev.title ?? "")-\(Int(ev.startDate.timeIntervalSince1970))"
            return CalendarEventItem(
                id: uid,
                title: ev.title?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false ? ev.title! : tr("Sans titre", "Untitled"),
                startDate: ev.startDate,
                endDate: ev.endDate,
                calendarName: ev.calendar?.title ?? "Apple Calendar",
                colorHex: hex,
                attendees: attendees,
                location: ev.location ?? "",
                meetingURL: url,
                source: "apple"
            )
        }
    }

    private static func hexString(from cgColor: CGColor?) -> String? {
        guard let cg = cgColor, let ns = NSColor(cgColor: cg)?.usingColorSpace(.sRGB) else { return nil }
        return String(format: "#%02X%02X%02X", Int(ns.redComponent * 255), Int(ns.greenComponent * 255), Int(ns.blueComponent * 255))
    }

    // MARK: - Google Calendar (.ics RFC 5545)

    nonisolated private static func fetchICS(url: URL) async throws -> [CalendarEventItem] {
        var req = URLRequest(url: url)
        req.timeoutInterval = 15
        req.cachePolicy = .reloadIgnoringLocalCacheData
        let (data, resp) = try await URLSession.shared.data(for: req)
        if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw AIError("HTTP \(http.statusCode)")
        }
        guard let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) else {
            throw AIError("Unreadable ICS feed")
        }
        return parseICS(text)
    }

    nonisolated static func parseICS(_ raw: String) -> [CalendarEventItem] {
        // RFC 5545 line unfolding: CRLF/LF followed by space or tab continues previous line.
        let normalized = raw.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n")
        var lines: [String] = []
        for line in normalized.components(separatedBy: "\n") {
            if (line.hasPrefix(" ") || line.hasPrefix("\t")), !lines.isEmpty {
                lines[lines.count - 1] += String(line.dropFirst())
            } else {
                lines.append(line)
            }
        }

        let windowStart = Date().addingTimeInterval(-15 * 60)
        let windowEnd = Date().addingTimeInterval(14 * 24 * 3600)
        var calName = "Google Agenda"
        var out: [CalendarEventItem] = []

        var inEvent = false
        var uid = ""
        var summary = ""
        var location = ""
        var desc = ""
        var startDate: Date?
        var endDate: Date?
        var isAllDay = false
        var rrule = ""
        var attendees: [String] = []

        func flushEvent() {
            guard let s = startDate, !isAllDay else { return }
            let e = endDate ?? s.addingTimeInterval(3600)
            let duration = max(60, e.timeIntervalSince(s))
            let title = unescapeICS(summary.isEmpty ? "Sans titre" : summary)
            let loc = unescapeICS(location)
            let link = extractMeetingURL(from: "\(loc) \(unescapeICS(desc))")
            let baseID = uid.isEmpty ? "\(title)-\(Int(s.timeIntervalSince1970))" : uid

            let occurrences = expandOccurrences(start: s, rrule: rrule, windowStart: windowStart, windowEnd: windowEnd)
            for occ in occurrences {
                let occEnd = occ.addingTimeInterval(duration)
                guard occEnd >= windowStart && occ <= windowEnd else { continue }
                let itemID = occurrences.count > 1 ? "\(baseID)-\(Int(occ.timeIntervalSince1970))" : baseID
                out.append(CalendarEventItem(
                    id: itemID,
                    title: title,
                    startDate: occ,
                    endDate: occEnd,
                    calendarName: calName,
                    colorHex: "#5E9BFF",
                    attendees: attendees,
                    location: loc,
                    meetingURL: link,
                    source: "google"
                ))
            }
        }

        for line in lines {
            if line == "BEGIN:VEVENT" {
                inEvent = true
                uid = ""; summary = ""; location = ""; desc = ""; rrule = ""
                startDate = nil; endDate = nil; isAllDay = false; attendees = []
                continue
            }
            if line == "END:VEVENT" {
                if inEvent { flushEvent() }
                inEvent = false
                continue
            }
            guard let colon = line.firstIndex(of: ":") else { continue }
            let left = String(line[..<colon])
            let value = String(line[line.index(after: colon)...])
            let parts = left.components(separatedBy: ";")
            let prop = parts[0].uppercased()

            if !inEvent {
                if prop == "X-WR-CALNAME" && !value.isEmpty { calName = unescapeICS(value) }
                continue
            }
            switch prop {
            case "UID": uid = value
            case "SUMMARY": summary = value
            case "LOCATION": location = value
            case "DESCRIPTION": desc = value
            case "RRULE": rrule = value
            case "DTSTART":
                if left.contains("VALUE=DATE") && !value.contains("T") { isAllDay = true }
                startDate = parseICSDate(value: value, params: parts)
            case "DTEND":
                endDate = parseICSDate(value: value, params: parts)
            case "ATTENDEE":
                if let cn = parts.first(where: { $0.uppercased().hasPrefix("CN=") }) {
                    let name = String(cn.dropFirst(3)).trimmingCharacters(in: CharacterSet(charactersIn: "\" "))
                    if !name.isEmpty { attendees.append(name) }
                } else {
                    let mail = value.replacingOccurrences(of: "mailto:", with: "", options: .caseInsensitive)
                    if !mail.isEmpty { attendees.append(mail) }
                }
            default: break
            }
        }
        return out
    }

    nonisolated private static func parseICSDate(value: String, params: [String]) -> Date? {
        let tzParam = params.first(where: { $0.uppercased().hasPrefix("TZID=") }).map { String($0.dropFirst(5)) }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        if value.hasSuffix("Z") {
            f.timeZone = TimeZone(secondsFromGMT: 0)
            f.dateFormat = "yyyyMMdd'T'HHmmss'Z'"
            return f.date(from: value)
        }
        if value.contains("T") {
            f.timeZone = tzParam.flatMap(TimeZone.init(identifier:)) ?? .current
            f.dateFormat = "yyyyMMdd'T'HHmmss"
            return f.date(from: value)
        }
        f.timeZone = .current
        f.dateFormat = "yyyyMMdd"
        return f.date(from: value)
    }

    nonisolated private static func expandOccurrences(start: Date, rrule: String, windowStart: Date, windowEnd: Date) -> [Date] {
        guard !rrule.isEmpty else { return [start] }
        var map: [String: String] = [:]
        for pair in rrule.components(separatedBy: ";") {
            let kv = pair.components(separatedBy: "=")
            if kv.count == 2 { map[kv[0].uppercased()] = kv[1].uppercased() }
        }
        let freq = map["FREQ"] ?? ""
        let interval = max(1, Int(map["INTERVAL"] ?? "1") ?? 1)
        let until = map["UNTIL"].flatMap { parseICSDate(value: $0, params: []) }
        let limitDate = until.map { min($0, windowEnd) } ?? windowEnd
        guard start <= limitDate else { return [] }

        let component: Calendar.Component
        switch freq {
        case "DAILY": component = .day
        case "WEEKLY": component = .weekOfYear
        case "MONTHLY": component = .month
        default: return [start]
        }
        let cal = Calendar.current
        var dates: [Date] = []
        var cur = start
        var guardCount = 0
        while cur <= limitDate && guardCount < 600 {
            guardCount += 1
            if cur >= windowStart.addingTimeInterval(-3600) {
                dates.append(cur)
            }
            guard let next = cal.date(byAdding: component, value: interval, to: cur) else { break }
            cur = next
        }
        return dates
    }

    nonisolated private static func unescapeICS(_ s: String) -> String {
        s.replacingOccurrences(of: "\\n", with: "\n")
            .replacingOccurrences(of: "\\,", with: ",")
            .replacingOccurrences(of: "\\;", with: ";")
            .replacingOccurrences(of: "\\\\", with: "\\")
    }

    nonisolated private static func extractMeetingURL(from text: String) -> String? {
        let patterns = ["https://meet.google.com/", "https://zoom.us/", "https://teams.microsoft.com/", "https://app.gather.town/"]
        for word in text.components(separatedBy: .whitespacesAndNewlines) {
            let cleaned = word.trimmingCharacters(in: CharacterSet(charactersIn: "<>()[]\"'.,;"))
            if patterns.contains(where: { cleaned.hasPrefix($0) }) { return cleaned }
        }
        return nil
    }

    nonisolated private static func mergeAndSort(_ items: [CalendarEventItem]) -> [CalendarEventItem] {
        var seen = Set<String>()
        var unique: [CalendarEventItem] = []
        for item in items.sorted(by: { $0.startDate < $1.startDate }) {
            let minuteBucket = Int(item.startDate.timeIntervalSince1970 / 60)
            let dedupKey = "\(item.title.lowercased())|\(minuteBucket)"
            if seen.insert(dedupKey).inserted {
                unique.append(item)
            }
        }
        return unique
    }
}

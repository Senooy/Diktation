// Éditeur Markdown natif AppKit (NSTextView) avec rendu typographique en direct,
// continuation automatique des listes/cases à cocher, raccourcis (⌘B, ⌘I, ⌘E, ⌘⇧L)
// et moteur de rendu Markdown enrichi avec cases à cocher interactives.

import AppKit
import SwiftUI

enum MarkdownAction: Sendable {
    case heading(Int)
    case bold
    case italic
    case code
    case bullet
    case checkbox
    case quote
}

@MainActor
final class MarkdownEditorController: ObservableObject {
    weak var textView: MarkdownNSTextView?

    func apply(_ action: MarkdownAction) {
        textView?.applyMarkdown(action)
    }
}

struct NativeMarkdownEditor: View {
    @Binding var text: String
    var placeholder: String
    var minHeight: CGFloat = 440
    var showToolbar: Bool = false
    @StateObject private var controller = MarkdownEditorController()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if showToolbar {
                MarkdownFormatBar(controller: controller)
            }
            ZStack(alignment: .topLeading) {
                if text.isEmpty {
                    Text(placeholder)
                        .body(15)
                        .foregroundStyle(Ink.muted.opacity(0.75))
                        .lineSpacing(5)
                        .padding(.top, 2)
                        .padding(.leading, 4)
                        .allowsHitTesting(false)
                }
                MarkdownTextViewRepresentable(text: $text, controller: controller)
                    .frame(minHeight: minHeight)
            }
        }
    }
}

private struct MarkdownFormatBar: View {
    let controller: MarkdownEditorController

    var body: some View {
        HStack(spacing: 4) {
            barButton(label: "H1", help: tr("Titre 1", "Heading 1")) { controller.apply(.heading(1)) }
            barButton(label: "H2", help: tr("Titre 2", "Heading 2")) { controller.apply(.heading(2)) }
            divider
            iconButton("bold", help: tr("Gras (⌘B)", "Bold (⌘B)")) { controller.apply(.bold) }
            iconButton("italic", help: tr("Italique (⌘I)", "Italic (⌘I)")) { controller.apply(.italic) }
            iconButton("chevron.left.forwardslash.chevron.right", help: tr("Code (⌘E)", "Inline code (⌘E)")) { controller.apply(.code) }
            divider
            iconButton("list.bullet", help: tr("Liste à puces", "Bullet list")) { controller.apply(.bullet) }
            iconButton("checklist", help: tr("Liste de tâches (⌘⇧L)", "Checklist (⌘⇧L)")) { controller.apply(.checkbox) }
            iconButton("text.quote", help: tr("Citation", "Blockquote")) { controller.apply(.quote) }
            Spacer()
            Text("Markdown").font(.system(size: 10.5, weight: .medium)).foregroundStyle(Ink.muted.opacity(0.7))
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
        .background(RoundedRectangle(cornerRadius: 8).fill(Ink.canvas.opacity(0.65)))
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Ink.hairline, lineWidth: 0.7))
    }

    private var divider: some View {
        Rectangle().fill(Ink.hairline).frame(width: 1, height: 14).padding(.horizontal, 3)
    }

    private func barButton(label: String, help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label)
                .font(.system(size: 11, weight: .semibold, design: .serif))
                .foregroundStyle(Ink.secondary)
                .frame(width: 26, height: 22)
                .contentShape(Rectangle())
        }
        .buttonStyle(FormatBarButtonStyle())
        .help(help)
    }

    private func iconButton(_ symbol: String, help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Ink.secondary)
                .frame(width: 26, height: 22)
                .contentShape(Rectangle())
        }
        .buttonStyle(FormatBarButtonStyle())
        .help(help)
    }
}

private struct FormatBarButtonStyle: ButtonStyle {
    @State private var hovered = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(RoundedRectangle(cornerRadius: 5).fill(hovered ? Ink.hover : .clear))
            .onHover { hovered = $0 }
    }
}

// MARK: - NSViewRepresentable + NSTextView Markdown natif

private struct MarkdownTextViewRepresentable: NSViewRepresentable {
    @Binding var text: String
    let controller: MarkdownEditorController

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    func makeNSView(context: Context) -> NSScrollView {
        let scrollView = NSScrollView()
        scrollView.hasVerticalScroller = false
        scrollView.hasHorizontalScroller = false
        scrollView.drawsBackground = false
        scrollView.borderType = .noBorder

        let textView = MarkdownNSTextView()
        textView.delegate = context.coordinator
        textView.isRichText = true
        textView.allowsUndo = true
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = true
        textView.drawsBackground = false
        textView.textContainerInset = NSSize(width: 0, height: 2)
        textView.textContainer?.lineFragmentPadding = 4
        textView.textContainer?.widthTracksTextView = true
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]

        textView.string = text
        textView.applyLiveMarkdownStyling()
        controller.textView = textView

        scrollView.documentView = textView
        return scrollView
    }

    func updateNSView(_ nsView: NSScrollView, context: Context) {
        guard let textView = nsView.documentView as? MarkdownNSTextView else { return }
        controller.textView = textView
        let appearanceChanged = textView.lastEffectiveAppearanceName != nsView.effectiveAppearance.name
        if textView.string != text {
            let sel = textView.selectedRange()
            textView.string = text
            textView.applyLiveMarkdownStyling()
            let clamped = NSRange(location: min(sel.location, (text as NSString).length), length: 0)
            textView.setSelectedRange(clamped)
        } else if appearanceChanged {
            textView.applyLiveMarkdownStyling()
        }
    }

    final class Coordinator: NSObject, NSTextViewDelegate {
        var parent: MarkdownTextViewRepresentable
        var isUpdating = false

        init(_ parent: MarkdownTextViewRepresentable) {
            self.parent = parent
        }

        func textDidChange(_ notification: Notification) {
            guard !isUpdating, let tv = notification.object as? MarkdownNSTextView else { return }
            isUpdating = true
            tv.applyLiveMarkdownStyling()
            parent.text = tv.string
            isUpdating = false
        }
    }
}

final class MarkdownNSTextView: NSTextView {
    var lastEffectiveAppearanceName: NSAppearance.Name?

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyLiveMarkdownStyling()
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        guard let chars = event.charactersIgnoringModifiers?.lowercased() else {
            return super.performKeyEquivalent(with: event)
        }
        if flags == .command {
            switch chars {
            case "b": applyMarkdown(.bold); return true
            case "i": applyMarkdown(.italic); return true
            case "e": applyMarkdown(.code); return true
            default: break
            }
        } else if flags == [.command, .shift], chars == "l" {
            applyMarkdown(.checkbox)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func insertNewline(_ sender: Any?) {
        let ns = string as NSString
        let sel = selectedRange()
        guard sel.length == 0 else {
            super.insertNewline(sender)
            return
        }
        let lineRange = ns.lineRange(for: sel)
        let line = ns.substring(with: lineRange).replacingOccurrences(of: "\n", with: "")

        // Auto-continuation des listes, cases à cocher et citations
        let patterns: [(String, (NSTextCheckingResult, NSString) -> String)] = [
            (#"^(\s*)- \[[ xX]\] (.*)$"#, { m, s in
                let indent = s.substring(with: m.range(at: 1))
                let body = s.substring(with: m.range(at: 2))
                return body.trimmingCharacters(in: .whitespaces).isEmpty ? "" : "\(indent)- [ ] "
            }),
            (#"^(\s*)([-*]) (.*)$"#, { m, s in
                let indent = s.substring(with: m.range(at: 1))
                let bullet = s.substring(with: m.range(at: 2))
                let body = s.substring(with: m.range(at: 3))
                return body.trimmingCharacters(in: .whitespaces).isEmpty ? "" : "\(indent)\(bullet) "
            }),
            (#"^(\s*)(\d+)\. (.*)$"#, { m, s in
                let indent = s.substring(with: m.range(at: 1))
                let num = Int(s.substring(with: m.range(at: 2))) ?? 1
                let body = s.substring(with: m.range(at: 3))
                return body.trimmingCharacters(in: .whitespaces).isEmpty ? "" : "\(indent)\(num + 1). "
            }),
            (#"^(\s*)> (.*)$"#, { m, s in
                let indent = s.substring(with: m.range(at: 1))
                let body = s.substring(with: m.range(at: 2))
                return body.trimmingCharacters(in: .whitespaces).isEmpty ? "" : "\(indent)> "
            }),
        ]

        let lineNS = line as NSString
        let full = NSRange(location: 0, length: lineNS.length)
        for (pat, nextPrefix) in patterns {
            if let rx = try? NSRegularExpression(pattern: pat), let match = rx.firstMatch(in: line, range: full) {
                let continuation = nextPrefix(match, lineNS)
                if continuation.isEmpty {
                    // Ligne de liste vide : sortir de la liste
                    let cleanRange = NSRange(location: lineRange.location, length: lineNS.length)
                    if shouldChangeText(in: cleanRange, replacementString: "") {
                        replaceCharacters(in: cleanRange, with: "")
                        didChangeText()
                    }
                    return
                } else {
                    let insertion = "\n\(continuation)"
                    if shouldChangeText(in: sel, replacementString: insertion) {
                        replaceCharacters(in: sel, with: insertion)
                        didChangeText()
                    }
                    return
                }
            }
        }
        super.insertNewline(sender)
    }

    override func insertTab(_ sender: Any?) {
        let ns = string as NSString
        let lineRange = ns.lineRange(for: selectedRange())
        let line = ns.substring(with: lineRange)
        if line.trimmingCharacters(in: .whitespaces).hasPrefix("- ") || line.trimmingCharacters(in: .whitespaces).hasPrefix("* ") {
            let insertAt = NSRange(location: lineRange.location, length: 0)
            if shouldChangeText(in: insertAt, replacementString: "  ") {
                replaceCharacters(in: insertAt, with: "  ")
                didChangeText()
                return
            }
        }
        super.insertTab(sender)
    }

    override func insertBacktab(_ sender: Any?) {
        let ns = string as NSString
        let lineRange = ns.lineRange(for: selectedRange())
        let line = ns.substring(with: lineRange)
        if line.hasPrefix("  ") {
            let del = NSRange(location: lineRange.location, length: 2)
            if shouldChangeText(in: del, replacementString: "") {
                replaceCharacters(in: del, with: "")
                didChangeText()
                return
            }
        }
        super.insertBacktab(sender)
    }

    func applyMarkdown(_ action: MarkdownAction) {
        window?.makeFirstResponder(self)
        let ns = string as NSString
        let sel = selectedRange()
        switch action {
        case .bold:
            wrapSelection(with: "**")
        case .italic:
            wrapSelection(with: "*")
        case .code:
            wrapSelection(with: "`")
        case .heading(let level):
            toggleLinePrefix(String(repeating: "#", count: level) + " ")
        case .bullet:
            toggleLinePrefix("- ")
        case .checkbox:
            toggleLinePrefix("- [ ] ")
        case .quote:
            toggleLinePrefix("> ")
        }
        _ = ns
        _ = sel
    }

    private func wrapSelection(with marker: String) {
        let ns = string as NSString
        let sel = selectedRange()
        let selected = ns.substring(with: sel)
        let mLen = (marker as NSString).length
        if selected.hasPrefix(marker) && selected.hasSuffix(marker) && selected.count >= marker.count * 2 {
            let inner = String(selected.dropFirst(marker.count).dropLast(marker.count))
            if shouldChangeText(in: sel, replacementString: inner) {
                replaceCharacters(in: sel, with: inner)
                setSelectedRange(NSRange(location: sel.location, length: (inner as NSString).length))
                didChangeText()
            }
        } else {
            let wrapped = "\(marker)\(selected)\(marker)"
            if shouldChangeText(in: sel, replacementString: wrapped) {
                replaceCharacters(in: sel, with: wrapped)
                setSelectedRange(NSRange(location: sel.location + mLen, length: sel.length))
                didChangeText()
            }
        }
    }

    private func toggleLinePrefix(_ prefix: String) {
        let ns = string as NSString
        let sel = selectedRange()
        let lineRange = ns.lineRange(for: sel)
        let line = ns.substring(with: lineRange)
        if line.hasPrefix(prefix) {
            let del = NSRange(location: lineRange.location, length: (prefix as NSString).length)
            if shouldChangeText(in: del, replacementString: "") {
                replaceCharacters(in: del, with: "")
                didChangeText()
            }
        } else {
            let ins = NSRange(location: lineRange.location, length: 0)
            if shouldChangeText(in: ins, replacementString: prefix) {
                replaceCharacters(in: ins, with: prefix)
                setSelectedRange(NSRange(location: sel.location + (prefix as NSString).length, length: sel.length))
                didChangeText()
            }
        }
    }

    func applyLiveMarkdownStyling() {
        guard let storage = textStorage else { return }
        lastEffectiveAppearanceName = effectiveAppearance.name
        let isDark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua

        let primary = isDark ? NSColor(srgbRed: 0.925, green: 0.925, blue: 0.914, alpha: 1) : NSColor(srgbRed: 0.122, green: 0.122, blue: 0.114, alpha: 1)
        let secondary = isDark ? NSColor(srgbRed: 0.627, green: 0.627, blue: 0.612, alpha: 1) : NSColor(srgbRed: 0.404, green: 0.400, blue: 0.380, alpha: 1)
        let muted = isDark ? NSColor(srgbRed: 0.478, green: 0.478, blue: 0.463, alpha: 1) : NSColor(srgbRed: 0.561, green: 0.557, blue: 0.533, alpha: 1)
        let accent = isDark ? NSColor(srgbRed: 0.608, green: 0.753, blue: 0.890, alpha: 1) : NSColor(srgbRed: 0.306, green: 0.475, blue: 0.655, alpha: 1)
        let fresh = isDark ? NSColor(srgbRed: 0.431, green: 0.769, blue: 0.529, alpha: 1) : NSColor(srgbRed: 0.208, green: 0.541, blue: 0.333, alpha: 1)
        let codeBg = isDark ? NSColor(white: 1, alpha: 0.065) : NSColor(white: 0, alpha: 0.05)

        let baseFont = NSFont.systemFont(ofSize: 15, weight: .regular)
        let boldFont = NSFont.systemFont(ofSize: 15, weight: .semibold)
        let italicFont = NSFontManager.shared.convert(baseFont, toHaveTrait: .italicFontMask)
        let monoFont = NSFont.monospacedSystemFont(ofSize: 13.5, weight: .regular)
        let h1Font = NSFont(descriptor: NSFont.systemFont(ofSize: 23, weight: .regular).fontDescriptor.withDesign(.serif) ?? baseFont.fontDescriptor, size: 23) ?? NSFont.systemFont(ofSize: 23, weight: .regular)
        let h2Font = NSFont(descriptor: NSFont.systemFont(ofSize: 19, weight: .regular).fontDescriptor.withDesign(.serif) ?? baseFont.fontDescriptor, size: 19) ?? NSFont.systemFont(ofSize: 19, weight: .regular)
        let h3Font = NSFont.systemFont(ofSize: 15.5, weight: .medium)

        let basePara = NSMutableParagraphStyle()
        basePara.lineSpacing = 5
        basePara.paragraphSpacing = 4

        let baseAttrs: [NSAttributedString.Key: Any] = [
            .font: baseFont,
            .foregroundColor: primary,
            .paragraphStyle: basePara,
        ]
        typingAttributes = baseAttrs
        insertionPointColor = accent

        let ns = storage.string as NSString
        let fullRange = NSRange(location: 0, length: ns.length)
        guard fullRange.length > 0 else { return }

        storage.beginEditing()
        storage.setAttributes(baseAttrs, range: fullRange)

        // Passe ligne par ligne (titres, citations, listes, cases à cocher, séparateurs)
        ns.enumerateSubstrings(in: fullRange, options: [.byLines, .substringNotRequired]) { _, lineRange, _, _ in
            let line = ns.substring(with: lineRange)
            if line.hasPrefix("### ") {
                storage.addAttributes([.font: h3Font, .foregroundColor: primary], range: lineRange)
                storage.addAttribute(.foregroundColor, value: muted, range: NSRange(location: lineRange.location, length: 4))
            } else if line.hasPrefix("## ") {
                let p = NSMutableParagraphStyle(); p.lineSpacing = 4; p.paragraphSpacingBefore = 8; p.paragraphSpacing = 4
                storage.addAttributes([.font: h2Font, .foregroundColor: primary, .paragraphStyle: p], range: lineRange)
                storage.addAttribute(.foregroundColor, value: muted, range: NSRange(location: lineRange.location, length: 3))
            } else if line.hasPrefix("# ") {
                let p = NSMutableParagraphStyle(); p.lineSpacing = 4; p.paragraphSpacingBefore = 10; p.paragraphSpacing = 6
                storage.addAttributes([.font: h1Font, .foregroundColor: primary, .paragraphStyle: p], range: lineRange)
                storage.addAttribute(.foregroundColor, value: muted, range: NSRange(location: lineRange.location, length: 2))
            } else if line.hasPrefix("> ") {
                let p = NSMutableParagraphStyle(); p.lineSpacing = 5; p.headIndent = 16; p.firstLineHeadIndent = 16
                storage.addAttributes([.font: italicFont, .foregroundColor: secondary, .paragraphStyle: p], range: lineRange)
                storage.addAttribute(.foregroundColor, value: accent, range: NSRange(location: lineRange.location, length: 1))
            } else if line.trimmingCharacters(in: .whitespaces) == "---" || line.trimmingCharacters(in: .whitespaces) == "***" {
                storage.addAttribute(.foregroundColor, value: muted, range: lineRange)
            } else if let rx = try? NSRegularExpression(pattern: #"^(\s*)(- \[[ xX]\]) "#),
                      let m = rx.firstMatch(in: line, range: NSRange(location: 0, length: (line as NSString).length)) {
                let boxRange = NSRange(location: lineRange.location + m.range(at: 2).location, length: m.range(at: 2).length)
                let checked = line.contains("[x]") || line.contains("[X]")
                let p = NSMutableParagraphStyle(); p.lineSpacing = 5; p.headIndent = 20
                storage.addAttribute(.paragraphStyle, value: p, range: lineRange)
                storage.addAttributes([.font: monoFont, .foregroundColor: checked ? fresh : accent], range: boxRange)
                if checked {
                    let bodyStart = lineRange.location + m.range.length
                    let bodyLen = lineRange.location + lineRange.length - bodyStart
                    if bodyLen > 0 {
                        storage.addAttributes([
                            .foregroundColor: muted,
                            .strikethroughStyle: NSUnderlineStyle.single.rawValue,
                        ], range: NSRange(location: bodyStart, length: bodyLen))
                    }
                }
            } else if let rx = try? NSRegularExpression(pattern: #"^(\s*)([-*]|\d+\.) "#),
                      let m = rx.firstMatch(in: line, range: NSRange(location: 0, length: (line as NSString).length)) {
                let markerRange = NSRange(location: lineRange.location + m.range(at: 2).location, length: m.range(at: 2).length)
                let p = NSMutableParagraphStyle(); p.lineSpacing = 5; p.headIndent = 18
                storage.addAttribute(.paragraphStyle, value: p, range: lineRange)
                storage.addAttribute(.foregroundColor, value: accent, range: markerRange)
            }
        }

        // Styles inline : **gras**, *italique*, ~~barré~~, `code`, [MM:SS], [texte](url)
        func match(_ pattern: String, _ apply: (NSTextCheckingResult) -> Void) {
            guard let rx = try? NSRegularExpression(pattern: pattern) else { return }
            for m in rx.matches(in: storage.string, range: fullRange) { apply(m) }
        }

        match(#"(\*\*)(.+?)(\*\*)"#) { m in
            storage.addAttribute(.font, value: boldFont, range: m.range(at: 2))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 3))
        }
        match(#"(?<!\*)\*(?!\*)(.+?)(?<!\*)\*(?!\*)"#) { m in
            storage.addAttribute(.font, value: italicFont, range: m.range(at: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: NSRange(location: m.range.location, length: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: NSRange(location: m.range.location + m.range.length - 1, length: 1))
        }
        match(#"(~~)(.+?)(~~)"#) { m in
            storage.addAttributes([.strikethroughStyle: NSUnderlineStyle.single.rawValue, .foregroundColor: muted], range: m.range(at: 2))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 3))
        }
        match(#"(`)([^`\n]+)(`)"#) { m in
            storage.addAttributes([.font: monoFont, .foregroundColor: accent, .backgroundColor: codeBg], range: m.range(at: 2))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 3))
        }
        match(#"\[\d{1,2}:\d{2}\]"#) { m in
            storage.addAttributes([.font: monoFont, .foregroundColor: accent, .backgroundColor: codeBg], range: m.range)
        }
        match(#"\[([^\]]+)\]\(([^)]+)\)"#) { m in
            storage.addAttributes([.foregroundColor: accent, .underlineStyle: NSUnderlineStyle.single.rawValue], range: m.range(at: 1))
            storage.addAttribute(.foregroundColor, value: muted, range: m.range(at: 2))
        }

        storage.endEditing()
    }
}

// MARK: - Rendu Markdown riche (Enrichie & Chat) avec cases interactives et blocs de code

struct MarkdownBlockView: View {
    let markdown: String
    var onTimestampTap: ((Int) -> Void)? = nil
    var onToggleCheckbox: ((Int) -> Void)? = nil

    private struct Block: Identifiable {
        let id: Int
        let kind: Kind
        enum Kind {
            case spacer
            case heading(Int, String)
            case checkbox(lineIndex: Int, checked: Bool, text: String)
            case bullet(String)
            case numbered(String, String)
            case quote(String)
            case codeBlock(String)
            case divider
            case paragraph(String)
        }
    }

    private var blocks: [Block] {
        let lines = markdown.components(separatedBy: "\n")
        var out: [Block] = []
        var i = 0
        while i < lines.count {
            let raw = lines[i]
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("```") {
                var codeLines: [String] = []
                i += 1
                while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                    codeLines.append(lines[i])
                    i += 1
                }
                out.append(Block(id: out.count, kind: .codeBlock(codeLines.joined(separator: "\n"))))
                i += 1
                continue
            }
            if line.isEmpty {
                out.append(Block(id: out.count, kind: .spacer))
            } else if line == "---" || line == "***" {
                out.append(Block(id: out.count, kind: .divider))
            } else if line.hasPrefix("### ") {
                out.append(Block(id: out.count, kind: .heading(3, String(line.dropFirst(4)))))
            } else if line.hasPrefix("## ") {
                out.append(Block(id: out.count, kind: .heading(2, String(line.dropFirst(3)))))
            } else if line.hasPrefix("# ") {
                out.append(Block(id: out.count, kind: .heading(1, String(line.dropFirst(2)))))
            } else if line.hasPrefix("> ") {
                out.append(Block(id: out.count, kind: .quote(String(line.dropFirst(2)))))
            } else if line.hasPrefix("- [ ] ") || line.hasPrefix("- [x] ") || line.hasPrefix("- [X] ") {
                let checked = !line.hasPrefix("- [ ] ")
                out.append(Block(id: out.count, kind: .checkbox(lineIndex: i, checked: checked, text: String(line.dropFirst(6)))))
            } else if line.hasPrefix("- ") || line.hasPrefix("* ") || line.hasPrefix("• ") {
                out.append(Block(id: out.count, kind: .bullet(String(line.dropFirst(2)))))
            } else if let dot = line.firstIndex(of: "."),
                      let num = Int(line[..<dot]),
                      line[line.index(after: dot)...].hasPrefix(" ") {
                let rest = String(line[line.index(dot, offsetBy: 2)...])
                out.append(Block(id: out.count, kind: .numbered("\(num).", rest)))
            } else {
                out.append(Block(id: out.count, kind: .paragraph(line)))
            }
            i += 1
        }
        return out
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(blocks) { block in
                switch block.kind {
                case .spacer:
                    Spacer().frame(height: 4)
                case .divider:
                    Divider().overlay(Ink.hairline).padding(.vertical, 6)
                case .heading(1, let text):
                    Text(inlineAttributed(text)).font(BrandFont.serif(22, weight: .semibold)).foregroundStyle(Ink.primary).padding(.top, 10)
                case .heading(2, let text):
                    Text(inlineAttributed(text)).font(BrandFont.serif(18, weight: .semibold)).foregroundStyle(Ink.primary).padding(.top, 10)
                case .heading(_, let text):
                    Text(inlineAttributed(text)).body(15, weight: .semibold).foregroundStyle(Ink.primary).padding(.top, 8)
                case .quote(let text):
                    HStack(spacing: 10) {
                        RoundedRectangle(cornerRadius: 1.5).fill(Ink.indigo.opacity(0.7)).frame(width: 3)
                        Text(inlineAttributed(text)).body(13.5).italic().foregroundStyle(Ink.secondary).lineSpacing(3)
                    }
                    .padding(.vertical, 2)
                case .codeBlock(let code):
                    Text(code)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(Ink.primary)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: 9).fill(Ink.canvas))
                        .overlay(RoundedRectangle(cornerRadius: 9).stroke(Ink.hairline, lineWidth: 0.8))
                case .checkbox(let lineIdx, let checked, let text):
                    HStack(alignment: .top, spacing: 8) {
                        Button {
                            withAnimation(Motion.tactile) { onToggleCheckbox?(lineIdx) }
                        } label: {
                            Image(systemName: checked ? "checkmark.square.fill" : "square")
                                .font(.system(size: 13.5))
                                .foregroundStyle(checked ? Ink.fresh : Ink.muted)
                                .contentTransition(.symbolEffect(.replace))
                                .scaleEffect(checked ? 1.0 : 0.96)
                                .padding(.top, 2)
                        }
                        .buttonStyle(PressStyle())
                        .disabled(onToggleCheckbox == nil)
                        lineWithTimestamps(text, muted: checked)
                    }
                case .bullet(let text):
                    HStack(alignment: .top, spacing: 8) {
                        Text("•").body(14, weight: .bold).foregroundStyle(Ink.indigo)
                        lineWithTimestamps(text, muted: false)
                    }
                case .numbered(let prefix, let text):
                    HStack(alignment: .top, spacing: 8) {
                        Text(prefix).body(13, weight: .semibold).foregroundStyle(Ink.secondary).monospacedDigit()
                        lineWithTimestamps(text, muted: false)
                    }
                case .paragraph(let text):
                    lineWithTimestamps(text, muted: false)
                }
            }
        }
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func lineWithTimestamps(_ text: String, muted: Bool) -> some View {
        let stamps = extractTimestamps(text)
        if let onTap = onTimestampTap, !stamps.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(inlineAttributed(text))
                    .body(13.5)
                    .foregroundStyle(muted ? Ink.muted : Ink.primary)
                    .strikethrough(muted)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 5) {
                    ForEach(stamps, id: \.0) { label, seconds in
                        Button { onTap(seconds) } label: {
                            HStack(spacing: 3) {
                                Image(systemName: "magnifyingglass").font(.system(size: 9))
                                Text(label).font(.system(size: 10.5, weight: .medium, design: .monospaced))
                            }
                            .foregroundStyle(Ink.indigo)
                            .padding(.horizontal, 7).padding(.vertical, 2)
                            .background(Capsule().fill(Ink.lavender))
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        } else {
            Text(inlineAttributed(text))
                .body(13.5)
                .foregroundStyle(muted ? Ink.muted : Ink.primary)
                .strikethrough(muted)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func inlineAttributed(_ text: String) -> AttributedString {
        (try? AttributedString(markdown: text, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)))
            ?? AttributedString(text)
    }

    private func extractTimestamps(_ text: String) -> [(String, Int)] {
        guard let regex = try? NSRegularExpression(pattern: #"\[(\d{1,2}):(\d{2})\]"#) else { return [] }
        let ns = text as NSString
        var out: [(String, Int)] = []
        var seen = Set<String>()
        for match in regex.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
            let label = ns.substring(with: match.range)
            if seen.insert(label).inserted,
               let m = Int(ns.substring(with: match.range(at: 1))),
               let s = Int(ns.substring(with: match.range(at: 2))) {
                out.append((label, m * 60 + s))
            }
        }
        return out
    }
}

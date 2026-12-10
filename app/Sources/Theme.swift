// Système visuel Diktation : palette pierre/charbon chaleureuse (#1C1C1B / #242423 / #2D2D2B)
// en sombre, papier ivoire chaleureux (#FAF9F6 / #F2F1ED) en clair, serif éditorial et chrome discret.

import AppKit
import CoreText
import SwiftUI

enum Ink {
    private static func dynamic(dark: UInt32, darkAlpha: CGFloat = 1, light: UInt32, lightAlpha: CGFloat = 1) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            let hex = isDark ? dark : light
            let alpha = isDark ? darkAlpha : lightAlpha
            let r = CGFloat((hex >> 16) & 0xFF) / 255
            let g = CGFloat((hex >> 8) & 0xFF) / 255
            let b = CGFloat(hex & 0xFF) / 255
            return NSColor(srgbRed: r, green: g, blue: b, alpha: alpha)
        })
    }

    /// Barre latérale gauche — charbon neutre-chaud (#212121 en sombre).
    static let sidebar = dynamic(dark: 0x212121, light: 0xF2F1ED)
    /// Fond principal — graphite aéré (#292929 en sombre).
    static let paper = dynamic(dark: 0x292929, light: 0xFAF9F6)
    /// Carte / surface posée (#353534 en sombre).
    static let canvas = dynamic(dark: 0x353534, light: 0xFFFFFF)
    /// Surface de pilule / barre flottante (#363535 en sombre).
    static let elevated = dynamic(dark: 0x3A3939, light: 0xEFECE6)
    /// Survol léger.
    static let hover = dynamic(dark: 0xFFFFFF, darkAlpha: 0.055, light: 0x1C1B18, lightAlpha: 0.045)
    /// Sélection active dans la barre latérale (#2E2E2F).
    static let selection = dynamic(dark: 0xFFFFFF, darkAlpha: 0.075, light: 0x1C1B18, lightAlpha: 0.07)

    /// Encre principale — blanc doux chaleureux sans excès de jaune.
    static let primary = dynamic(dark: 0xECECE9, light: 0x1F1F1D)
    /// Encre secondaire — gris pierre équilibré.
    static let secondary = dynamic(dark: 0xA0A09C, light: 0x676661)
    /// Encre discrète — métadonnées, heures, séparateurs.
    static let muted = dynamic(dark: 0x7A7A76, light: 0x8F8E88)
    /// Filet délicat.
    static let hairline = dynamic(dark: 0xFFFFFF, darkAlpha: 0.085, light: 0x1C1B18, lightAlpha: 0.085)
    static let wash = dynamic(dark: 0xFFFFFF, darkAlpha: 0.045, light: 0x1C1B18, lightAlpha: 0.035)

    /// Accent bleu ciel doux (barres calendrier, liens discrets).
    static let indigo = dynamic(dark: 0x9BC0E3, light: 0x4E79A7)
    /// Teinte douce associée.
    static let lavender = dynamic(dark: 0x9BC0E3, darkAlpha: 0.14, light: 0x4E79A7, lightAlpha: 0.10)
    /// Vert sauge doux (écoute active, statut prêt).
    static let fresh = dynamic(dark: 0x6EC487, light: 0x358A55)
    /// Corail doux (alertes, arrêt, suppression).
    static let coral = dynamic(dark: 0xE06C65, light: 0xC9463E)
    /// Ocre doux (avertissements légers).
    static let amber = dynamic(dark: 0xDFA854, light: 0xB87E24)

    /// Contraste bouton primaire.
    static let buttonFill = dynamic(dark: 0xECECE9, light: 0x1F1F1D)
    static let buttonInk = dynamic(dark: 0x212121, light: 0xFAF9F6)
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }

    init(hexString: String, fallback: Color = Ink.indigo) {
        let cleaned = hexString.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "#", with: "")
        guard cleaned.count == 6, let value = UInt32(cleaned, radix: 16) else {
            self = fallback
            return
        }
        self.init(hex: value)
    }
}

enum AppAppearance {
    static func colorScheme(for pref: String) -> ColorScheme? {
        switch pref {
        case "light": return .light
        case "system": return nil
        default: return .dark
        }
    }
}

// MARK: - Physique et micro-animations calibrées (organiques, jamais criardes)

enum Motion {
    /// Glissement d'une sélection active (sidebar, onglets, pilules).
    static let snappy = Animation.spring(response: 0.25, dampingFraction: 0.86)
    /// Changement de vue, tiroir qui glisse, contenu qui se déplie.
    static let gentle = Animation.spring(response: 0.34, dampingFraction: 0.88)
    /// Retour tactile sur un clic, une case à cocher ou un bouton.
    static let tactile = Animation.spring(response: 0.19, dampingFraction: 0.72)
    /// Ouverture / fermeture d'une modale flottante centrée.
    static let modal = Animation.spring(response: 0.30, dampingFraction: 0.84)
    /// Survol léger et discret.
    static let hover = Animation.easeOut(duration: 0.13)
}

/// Conteneur de modale flottante organique (fondu du fond + léger bloom centré, fermeture par clic extérieur ou Esc).
struct FloatingModalOverlay<Content: View>: View {
    @Binding var isPresented: Bool
    @ViewBuilder var content: () -> Content
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        if isPresented {
            ZStack {
                Color.black.opacity(0.46)
                    .ignoresSafeArea()
                    .transition(.opacity)
                    .onTapGesture {
                        withAnimation(reduceMotion ? .easeOut(duration: 0.15) : Motion.modal) {
                            isPresented = false
                        }
                    }

                content()
                    .clipShape(RoundedRectangle(cornerRadius: 16))
                    .overlay(RoundedRectangle(cornerRadius: 16).stroke(Ink.hairline, lineWidth: 1))
                    .shadow(color: .black.opacity(0.42), radius: 32, y: 14)
                    .transition(
                        reduceMotion
                            ? .opacity
                            : .asymmetric(
                                insertion: .opacity.combined(with: .scale(scale: 0.95)).combined(with: .offset(y: -8)),
                                removal: .opacity.combined(with: .scale(scale: 0.97))
                            )
                    )
            }
            .zIndex(50)
            .onExitCommand {
                withAnimation(reduceMotion ? .easeOut(duration: 0.15) : Motion.modal) {
                    isPresented = false
                }
            }
        }
    }
}

// MARK: - Typographie

enum BrandFont {
    private static let registered: Void = {
        if let url = Bundle.main.url(forResource: "Manrope", withExtension: "ttf", subdirectory: "Fonts") {
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }()

    static func text(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        _ = registered
        return .system(size: size, weight: weight, design: .default)
    }

    static func serif(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .serif)
    }
}

extension View {
    /// Titre éditorial en serif léger, calme et aéré.
    func display(_ size: CGFloat) -> some View {
        font(BrandFont.serif(size, weight: .regular))
            .tracking(-0.25)
            .foregroundStyle(Ink.primary)
    }

    func body(_ size: CGFloat, weight: Font.Weight = .regular) -> some View {
        font(BrandFont.text(size, weight: weight))
    }

    func pressable(_ pressed: Bool) -> some View {
        modifier(PressFeedback(pressed: pressed))
    }
}

private struct PressFeedback: ViewModifier {
    let pressed: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func body(content: Content) -> some View {
        content
            .scaleEffect(pressed && !reduceMotion ? 0.98 : 1)
            .opacity(pressed && reduceMotion ? 0.82 : 1)
            .animation(reduceMotion ? nil : .easeOut(duration: 0.13), value: pressed)
    }
}

// MARK: - Composants réutilisables

struct Card<Content: View>: View {
    var padding: CGFloat = 16
    var radius: CGFloat = 13
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: radius).fill(Ink.canvas))
            .overlay(RoundedRectangle(cornerRadius: radius).stroke(Ink.hairline, lineWidth: 0.85))
    }
}

struct SectionHeader: View {
    let title: String
    var subtitle: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).body(13.5, weight: .medium).foregroundStyle(Ink.primary)
            if let subtitle {
                Text(subtitle).body(12).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

struct Tag: View {
    let text: String
    var body: some View {
        Text(text.uppercased())
            .font(.system(size: 10, weight: .medium))
            .tracking(0.8)
            .foregroundStyle(Ink.secondary)
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Capsule().fill(Ink.elevated))
            .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.8))
    }
}

/// Bouton primaire sobre (pilule papier chaud).
struct BlackButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        HoverBox(pressed: configuration.isPressed) { hovered in
            configuration.label
                .body(12.5, weight: .medium)
                .foregroundStyle(Ink.buttonInk)
                .padding(.horizontal, 14)
                .frame(height: 31)
                .background(Capsule().fill(Ink.buttonFill.opacity(hovered ? 0.88 : 1)))
        }
    }
}

/// Bouton secondaire bordé (pilule discrète).
struct QuietButtonStyle: ButtonStyle {
    var destructive = false
    func makeBody(configuration: Configuration) -> some View {
        HoverBox(pressed: configuration.isPressed) { hovered in
            configuration.label
                .body(12.5, weight: .regular)
                .foregroundStyle(destructive ? Ink.coral : Ink.primary)
                .padding(.horizontal, 12)
                .frame(height: 30)
                .background(Capsule().fill(hovered ? Ink.elevated : Ink.canvas.opacity(0.85)))
                .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.85))
        }
    }
}

/// Icône nue dans une barre d'outils : zéro bordure au repos, halo doux au survol.
struct GhostIconButton: View {
    let symbol: String
    var tint: Color = Ink.secondary
    var help: String = ""
    var disabled: Bool = false
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 13, weight: .regular))
                .foregroundStyle(hovered && !disabled ? Ink.primary : tint)
                .contentTransition(.symbolEffect(.replace))
                .frame(width: 28, height: 28)
                .background(RoundedRectangle(cornerRadius: 7).fill(hovered && !disabled ? Ink.hover : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .disabled(disabled)
        .opacity(disabled ? 0.35 : 1)
        .help(help)
        .onHover { h in withAnimation(Motion.hover) { hovered = h } }
    }
}

/// Menu déroulant sobre sans teinte bleue système.
struct PillMenu<Content: View>: View {
    let icon: String?
    var iconColor: Color = Ink.secondary
    let title: String
    var borderless: Bool = false
    @ViewBuilder var content: () -> Content
    @State private var hovered = false

    var body: some View {
        Menu {
            content()
        } label: {
            HStack(spacing: 5) {
                if let icon {
                    Image(systemName: icon)
                        .font(.system(size: 11.5, weight: .regular))
                        .foregroundStyle(hovered ? Ink.primary : iconColor)
                }
                Text(title)
                    .body(12.5, weight: .regular)
                    .foregroundStyle(hovered ? Ink.primary : (borderless ? Ink.secondary : Ink.primary))
                    .lineLimit(1)
                Image(systemName: "chevron.down")
                    .font(.system(size: 8.5, weight: .medium))
                    .foregroundStyle(Ink.muted)
            }
            .padding(.horizontal, borderless ? 8 : 11)
            .frame(height: 28)
            .background(
                Group {
                    if borderless {
                        RoundedRectangle(cornerRadius: 7).fill(hovered ? Ink.hover : .clear)
                    } else {
                        Capsule().fill(hovered ? Ink.elevated : Ink.canvas)
                    }
                }
            )
            .overlay {
                if !borderless {
                    Capsule().stroke(Ink.hairline, lineWidth: 0.85)
                }
            }
            .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .onHover { hovered = $0 }
    }
}

/// Bouton sans décor qui s'enfonce légèrement.
struct PressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.pressable(configuration.isPressed)
    }
}

private struct HoverBox<Content: View>: View {
    let pressed: Bool
    @ViewBuilder var content: (Bool) -> Content
    @State private var hovered = false

    var body: some View {
        content(hovered)
            .pressable(pressed)
            .animation(.easeOut(duration: 0.13), value: hovered)
            .onHover { hovered = $0 }
    }
}

struct Keycap: View {
    let label: String
    var body: some View {
        Text(label)
            .font(.system(size: 11.5, weight: .medium))
            .foregroundStyle(Ink.primary)
            .padding(.horizontal, 8)
            .frame(minWidth: 26, minHeight: 24)
            .background(RoundedRectangle(cornerRadius: 6).fill(Ink.elevated))
            .overlay(RoundedRectangle(cornerRadius: 6).stroke(Ink.hairline, lineWidth: 0.85))
    }
}

struct ChordView: View {
    let label: String
    var body: some View {
        HStack(spacing: 4) {
            let parts = label.components(separatedBy: " + ")
            ForEach(Array(parts.enumerated()), id: \.offset) { i, part in
                if i > 0 { Text("+").body(11).foregroundStyle(Ink.muted) }
                Keycap(label: part)
            }
        }
    }
}

struct Field: View {
    let placeholder: String
    @Binding var text: String
    var onSubmit: () -> Void = {}
    @FocusState private var focused: Bool

    var body: some View {
        TextField(placeholder, text: $text)
            .textFieldStyle(.plain)
            .body(13)
            .foregroundStyle(Ink.primary)
            .focused($focused)
            .padding(.horizontal, 11)
            .frame(height: 34)
            .background(RoundedRectangle(cornerRadius: 9).fill(Ink.elevated))
            .overlay(RoundedRectangle(cornerRadius: 9).stroke(focused ? Ink.secondary.opacity(0.6) : Ink.hairline, lineWidth: focused ? 1.1 : 0.85))
            .animation(.easeOut(duration: 0.15), value: focused)
            .onSubmit(onSubmit)
    }
}

struct ToggleRow: View {
    let title: String
    let hint: String
    let isOn: Bool
    let set: @MainActor @Sendable (Bool) -> Void

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).body(13, weight: .regular).foregroundStyle(Ink.primary)
                Text(hint).body(11.5).foregroundStyle(Ink.secondary)
            }
            Spacer()
            Toggle("", isOn: Binding(get: { isOn }, set: set))
                .toggleStyle(.switch)
                .labelsHidden()
                .controlSize(.small)
                .tint(Ink.fresh)
        }
        .padding(.vertical, 10)
    }
}

struct NoticeBox: View {
    let text: String
    var action: String? = nil
    var run: () -> Void = {}

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: "exclamationmark.circle").foregroundStyle(Ink.coral)
            Text(text).body(12.5).foregroundStyle(Ink.primary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            if let action { Button(action, action: run).buttonStyle(BlackButtonStyle()) }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: 12).fill(Ink.coral.opacity(0.08)))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Ink.coral.opacity(0.25), lineWidth: 0.85))
    }
}

struct ListeningLabel: View {
    var text: String = tr("Appuyez sur les touches…", "Press the keys…")
    var dotSize: CGFloat = 6
    var fontSize: CGFloat = 12

    var body: some View {
        HStack(spacing: 6) {
            Oscillator(period: 1.2, autoreverses: true) { phase in
                Circle().fill(Ink.fresh).frame(width: dotSize, height: dotSize).opacity(0.3 + 0.7 * phase)
            }
            Text(text).body(fontSize).foregroundStyle(Ink.primary)
        }
        .transition(.opacity)
    }
}

struct Chip: View {
    let label: String
    let active: Bool
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Text(label)
                .body(12, weight: active ? .medium : .regular)
                .foregroundStyle(active ? Ink.buttonInk : Ink.secondary)
                .padding(.horizontal, 11)
                .frame(height: 28)
                .background(Capsule().fill(active ? Ink.buttonFill : (hovered ? Ink.hover : Ink.canvas)))
                .overlay(Capsule().stroke(active ? Color.clear : Ink.hairline, lineWidth: 0.85))
        }
        .buttonStyle(.plain)
        .animation(.snappy(duration: 0.16), value: active)
        .onHover { hovered = $0 }
    }
}

struct StatusDot: View {
    let ok: Bool
    var body: some View {
        Circle()
            .fill(ok ? Ink.fresh : Ink.coral)
            .frame(width: 6.5, height: 6.5)
            .animation(.easeInOut(duration: 0.2), value: ok)
    }
}

struct Oscillator<Content: View>: View {
    let period: Double
    var autoreverses = false
    @ViewBuilder var content: (Double) -> Content
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        if reduceMotion {
            content(0.5)
        } else {
            TimelineView(.animation) { timeline in
                let raw = (timeline.date.timeIntervalSinceReferenceDate / period).truncatingRemainder(dividingBy: 1)
                let p = raw < 0 ? raw + 1 : raw
                let phase = autoreverses ? 0.5 - 0.5 * cos(p * 2 * .pi) : p
                content(phase)
            }
        }
    }
}

struct FlowLayout: Layout {
    var spacing: CGFloat = 6

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxW = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, rowH: CGFloat = 0
        for s in subviews {
            let sz = s.sizeThatFits(.unspecified)
            if x + sz.width > maxW && x > 0 { y += rowH + spacing; x = 0; rowH = 0 }
            x += sz.width + spacing
            rowH = max(rowH, sz.height)
        }
        return CGSize(width: min(maxW, x), height: y + rowH)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, rowH: CGFloat = 0
        for s in subviews {
            let sz = s.sizeThatFits(.unspecified)
            if x + sz.width > bounds.maxX && x > bounds.minX { y += rowH + spacing; x = bounds.minX; rowH = 0 }
            s.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(sz))
            x += sz.width + spacing
            rowH = max(rowH, sz.height)
        }
    }
}

struct AuroraBackdrop: View {
    var body: some View {
        Ink.paper.allowsHitTesting(false).accessibilityHidden(true)
    }
}

struct BrandGlyph: View {
    var size: CGFloat = 28
    var body: some View {
        Image(systemName: "waveform")
            .font(.system(size: size * 0.46, weight: .medium))
            .foregroundStyle(Ink.buttonInk)
            .frame(width: size, height: size)
            .background(Ink.buttonFill, in: RoundedRectangle(cornerRadius: size * 0.28))
            .accessibilityHidden(true)
    }
}

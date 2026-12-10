// Fenêtre flottante discrète (Nub) ancrée au bord droit
// de l'écran pendant l'enregistrement ou la transcription d'une réunion.

import AppKit
import SwiftUI

@MainActor
final class FloatingNubController {
    static let shared = FloatingNubController()

    private var panel: NSPanel?
    private let stateModel = NubStateModel()

    private init() {}

    func sync(state: AppState) {
        let activeID = state.meetings.recording_id ?? state.meetings.processing_id
        guard state.prefs.show_nub, let id = activeID else {
            hide()
            return
        }
        let isRecording = state.meetings.recording_id != nil
        let title = state.meetings.items.first(where: { $0.id == id })?.title ?? tr("Réunion", "Meeting")
        stateModel.meetingID = id
        stateModel.title = title
        stateModel.isRecording = isRecording
        stateModel.elapsed = state.meetings.elapsed
        show()
    }

    private func show() {
        if panel == nil {
            let p = NSPanel(
                contentRect: NSRect(x: 0, y: 0, width: 158, height: 42),
                styleMask: [.borderless, .nonactivatingPanel],
                backing: .buffered,
                defer: false
            )
            p.level = .floating
            p.isOpaque = false
            p.backgroundColor = .clear
            p.hasShadow = true
            p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
            p.isMovableByWindowBackground = true
            p.contentView = NSHostingView(rootView: FloatingNubView(model: stateModel))
            panel = p
            placeOnRightEdge(p)
        }
        panel?.orderFrontRegardless()
    }

    private func hide() {
        panel?.orderOut(nil)
    }

    private func placeOnRightEdge(_ p: NSPanel) {
        guard let screen = NSScreen.main ?? NSScreen.screens.first else { return }
        let vis = screen.visibleFrame
        let x = vis.maxX - p.frame.width - 14
        let y = vis.midY - p.frame.height / 2
        p.setFrameOrigin(NSPoint(x: x, y: y))
    }
}

@MainActor
final class NubStateModel: ObservableObject {
    @Published var meetingID: Int64 = 0
    @Published var title: String = ""
    @Published var isRecording: Bool = false
    @Published var elapsed: Int = 0
}

private struct FloatingNubView: View {
    @ObservedObject var model: NubStateModel
    @State private var hovered = false

    private var elapsedLabel: String {
        String(format: "%02d:%02d", model.elapsed / 60, model.elapsed % 60)
    }

    var body: some View {
        HStack(spacing: 8) {
            if model.isRecording {
                Oscillator(period: 1.4, autoreverses: true) { phase in
                    Circle()
                        .fill(Ink.fresh)
                        .frame(width: 8, height: 8)
                        .opacity(0.45 + 0.55 * phase)
                }
                Text(elapsedLabel)
                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                    .foregroundStyle(.white)
            } else {
                ProgressView().controlSize(.mini).colorScheme(.dark)
                Text(tr("Cohere 2…", "Cohere 2…"))
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundStyle(.white.opacity(0.9))
            }
            Spacer(minLength: 2)
            Button {
                NSApp.setActivationPolicy(.regular)
                NSApp.activate(ignoringOtherApps: true)
                if let win = NSApp.windows.first(where: { $0.isVisible && !($0 is NSPanel) }) {
                    win.makeKeyAndOrderFront(nil)
                }
            } label: {
                Image(systemName: "arrow.up.left.and.arrow.down.right")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.85))
                    .frame(width: 22, height: 22)
                    .background(Circle().fill(.white.opacity(0.12)))
            }
            .buttonStyle(.plain)
            .help(tr("Ouvrir la note", "Open note"))

            if model.isRecording {
                Button {
                    CoreModel.shared.send("meeting_stop", ["id": model.meetingID])
                } label: {
                    Image(systemName: "stop.fill")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(.white)
                        .frame(width: 22, height: 22)
                        .background(Circle().fill(Ink.coral))
                }
                .buttonStyle(.plain)
                .help(tr("Terminer l'enregistrement", "Stop recording"))
            }
        }
        .padding(.horizontal, 12)
        .frame(width: 158, height: 40)
        .background(
            Capsule()
                .fill(Color(hex: 0x1A1A1C).opacity(hovered ? 0.98 : 0.92))
                .overlay(Capsule().stroke(.white.opacity(0.14), lineWidth: 0.9))
        )
        .onHover { hovered = $0 }
    }
}

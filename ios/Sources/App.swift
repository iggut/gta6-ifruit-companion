// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import AVFoundation
import UserNotifications

@main struct iFruitApp: App {
    @StateObject private var companion = Companion()
    var body: some Scene { WindowGroup { RootView().environmentObject(companion).preferredColorScheme(.dark) } }
}

struct RootView: View {
    @EnvironmentObject var model: Companion
    @Environment(\.scenePhase) var phase
    @State private var setup=false
    @State private var address=""
    @State private var token=""
    @State private var pin=""
    @State private var link=""
    @State private var manual = false
    @State private var showConfirmation = false
    private var proposal: PairLink? { try? PairLink.parse(link) }
    private var proposedBase: URL? {
        manual ? (try? Pairing.endpoint(address)) : proposal?.base
    }
    private var canPair: Bool {
        guard proposedBase != nil else { return false }
        return !manual || (!token.isEmpty && !pin.isEmpty)
    }
    @AppStorage("immersivePhone") private var immersivePhone = true
    @AppStorage("cameraGuide") private var cameraGuideRaw = 0
    @AppStorage("onboardingComplete") private var onboardingComplete = false
    @State private var showOnboarding = false
    @State private var controlsExpanded = false
    @State private var edgeSwipe: PhoneEdgeSwipe?
    @State private var cameraZoom = CameraZoom()
    private var cameraGuide: CameraGuide { CameraGuide(rawValue: cameraGuideRaw) ?? .none }
    private var immersiveActive: Bool {
        immersivePhone && model.phoneCall == nil && model.storyCall == nil && model.frame != nil && model.status?.phone_visible == true
    }
    var body: some View {
        VStack(spacing:immersiveActive ? 0 : 12){
            if !immersiveActive { HStack {
                VStack(alignment:.leading,spacing:4){Text("iFruit").font(.title2.bold());Text(model.message).font(.caption).foregroundStyle(.secondary)}
                Spacer();Circle().fill(model.ready ? .green : .orange).frame(width:8,height:8)
                Button { setup=true } label:{Image(systemName:"gearshape").font(.title2).padding(10)}.accessibilityLabel("Settings")
            }.padding(.horizontal,18) }
            if let notice=model.notice, model.phoneCall==nil, model.storyCall == nil { HStack{Image(systemName:notice.kind=="call" || notice.kind=="ring" ? "phone.fill":"message.fill");VStack(alignment:.leading){Text(notice.name).font(.headline);Text(notice.body ?? "Incoming call").font(.caption).lineLimit(2)};Spacer();Button {model.notice=nil} label:{Image(systemName:"xmark.circle.fill")}}.padding(12).background(.thinMaterial,in:RoundedRectangle(cornerRadius:16)).padding(.horizontal) }
            GeometryReader { geo in
                ZStack {
                    RoundedRectangle(cornerRadius:immersiveActive ? 0 : 25).fill(Color(white:0.065))
                    if let sc=model.storyCall, model.storyCallEnabled {
                        StoryCallView(call: sc)
                    } else if let call=model.phoneCall {
                        VStack(spacing:24) {
                            Image(systemName:call.phase == .ringing ? "phone.waveform.fill" : "phone.fill").font(.system(size:52)).foregroundStyle(.cyan)
                            Text(call.name).font(.largeTitle.bold()).multilineTextAlignment(.center)
                            Text(call.label).foregroundStyle(.secondary)
                            HStack(spacing:24) {
                                ForEach(call.actions,id:\.self) { action in
                                    Button { model.callAction(action) } label: {
                                        VStack(spacing:8) {
                                            Image(systemName:action == .answer ? "phone.fill" : "phone.down.fill").font(.title2).frame(width:64,height:64).background(action == .answer ? Color.green : Color.red,in:Circle())
                                            Text(action == .answer ? "Answer" : action == .decline ? "Decline" : action == .cancel ? "Cancel" : "Hang up").font(.caption)
                                        }.foregroundStyle(.white)
                                    }.disabled(model.callPending)
                                }
                            }.buttonStyle(.plain)
                            if model.callPending { ProgressView("Waiting for game…") }
                        }.padding(24)
                    } else if let frame=model.frame,model.status?.phone_visible==true {
                        let ratio=frame.image.size.width/frame.image.size.height
                        let width=min(geo.size.width,geo.size.height*ratio),height=width/ratio
                        Image(uiImage:frame.image).resizable().frame(width:width,height:height).clipShape(RoundedRectangle(cornerRadius:immersiveActive ? 0 : 16))
                            .overlay {
                                if model.status?.camera == true && !cameraGuide.lines.isEmpty {
                                    Canvas { context, size in
                                        var path = Path()
                                        for line in cameraGuide.lines {
                                            path.move(to: CGPoint(x: line.x1 * size.width, y: line.y1 * size.height))
                                            path.addLine(to: CGPoint(x: line.x2 * size.width, y: line.y2 * size.height))
                                        }
                                        context.stroke(path, with: .color(.white.opacity(0.55)), lineWidth: 1)
                                    }
                                    .allowsHitTesting(false)
                                }
                            }
                            .overlay {
                                Rectangle().fill(.clear).contentShape(Rectangle())
                                    .gesture(DragGesture(minimumDistance:0,coordinateSpace:.local)
                                        .onChanged { v in handlePhoneDrag(v,width:width,height:height,end:false) }
                                        .onEnded { v in handlePhoneDrag(v,width:width,height:height,end:true) })
                                    .simultaneousGesture(MagnifyGesture()
                                        .onChanged { v in
                                            guard model.ready, model.status?.camera == true else { return }
                                            if let action = cameraZoom.update(scale: Double(v.magnification)) { model.camera(action) }
                                        }
                                        .onEnded { _ in cameraZoom.reset() })
                            }
                            .onDisappear { edgeSwipe=nil; cameraZoom.reset() }
                            .accessibilityLabel("In-game phone display")
                            .accessibilityAction(named: Text("Back")) { performBack() }
                        if !model.ready { VStack { HStack{Spacer();Text(model.status?.view_only==true ? "View only" : "Synchronizing").font(.caption.bold()).padding(8).background(.ultraThinMaterial,in:Capsule())};Spacer() }.padding(12).allowsHitTesting(false) }
                    } else {
                        standbyView
                    }
                }.frame(maxWidth:.infinity,maxHeight:.infinity)
            }.padding(.horizontal,immersiveActive ? 0 : 12)
            if !immersiveActive && model.storyCall == nil { controlPanel }
        }
        .padding(.vertical,immersiveActive ? 0 : 8)
        .background(Color.black.ignoresSafeArea())
        .overlay(alignment:.bottom) {
            if immersiveActive {
                VStack(spacing:8) {
                    if controlsExpanded {
                        HStack {
                            Text(model.message).font(.caption).foregroundStyle(.secondary)
                            Spacer()
                            Button { controlsExpanded=false; setup=true } label: { Label("Settings",systemImage:"gearshape") }
                            Button { controlsExpanded=false } label: { Image(systemName:"xmark.circle.fill") }.accessibilityLabel("Hide controls")
                        }.font(.subheadline)
                        controlPanel
                    }
                    Button {
                        controlsExpanded.toggle()
                    } label: {
                        Image(systemName:controlsExpanded ? "chevron.down" : "ellipsis")
                            .font(.system(size:16,weight:.semibold))
                            .frame(width:56,height:30)
                            .background(.ultraThinMaterial,in:Capsule())
                            .contentShape(Rectangle())
                    }.buttonStyle(.plain)
                     .accessibilityLabel(controlsExpanded ? "Hide controls" : "Show controls")
                     .accessibilityHint("Access Settings, Back and game controls.")
                }
                .padding(controlsExpanded ? 12 : 4)
                .background {
                    if controlsExpanded { RoundedRectangle(cornerRadius:22).fill(.regularMaterial) }
                }
                .padding(.horizontal,12)
                .padding(.bottom,4)
            }
        }
        .statusBarHidden(immersiveActive)
        .onChange(of:immersiveActive) { _,_ in controlsExpanded=false }
        .onChange(of:model.status?.camera) { _,_ in cameraZoom.reset() }
        .onChange(of:model.status?.route) { _,_ in cameraZoom.reset() }
        .sheet(isPresented: $setup, onDismiss: {
            clearDraft()
            model.setForeground(phase == .active, settingsOpen: false)
        }) { setupView }
        .sheet(isPresented: $showOnboarding, onDismiss: {
            onboardingComplete = true
        }) {
            PermissionOnboardingSheet(isPresented: $showOnboarding)
        }
        .onAppear {
            if !onboardingComplete && link.isEmpty {
                showOnboarding = true
            }
        }
        .onChange(of: phase, initial: true) { _, new in
            if new != .active { edgeSwipe = nil; cameraZoom.reset() }
            model.setForeground(new == .active, settingsOpen: setup)
            // An iOS local network permission prompt can briefly make the scene
            // inactive. Only invalidate a pairing attempt on a real background.
            if new == .background && model.busy { model.disconnect() }
        }
        .onOpenURL { url in
            guard !model.busy else { return }
            showOnboarding = false
            clearDraft()
            link = url.absoluteString
            setup = true
        }
    }
    private var standbyView: some View {
        VStack(spacing: 18) {
            Image(systemName: "iphone").font(.system(size: 56, weight: .thin)).foregroundStyle(.cyan)
            if model.awaitingResume {
                Text("Display paused").font(.headline)
                Text(model.canWake ? "Resume when you’re ready." : "Waiting for the game to release the call.")
                    .font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
            } else {
                Text(model.connected ? "Phone stowed" : "Connect your iPhone").font(.headline)
                Text(model.connected ? "You can also open iFruit in the game." : "Start PengVIn or Vodka on the same network.")
                    .font(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
            Button(model.awaitingResume ? "Resume iFruit" : (model.connected ? "Open iFruit" : "Pair with PC")) {
                if model.connected { model.wake() } else { setup = true }
            }
            .disabled(model.connected && !model.canWake)
            .buttonStyle(.borderedProminent).tint(.cyan).foregroundStyle(.black)
        }.padding(25)
    }
    @ViewBuilder private var controlPanel: some View {
            if model.phoneCall==nil && model.status?.camera==true {
                HStack(spacing:8) { control("minus.magnifyingglass","Zoom −"){model.camera("zoom_out")};control("camera.shutter.button","Photo"){model.camera("take")};control("plus.magnifyingglass","Zoom +"){model.camera("zoom_in")};control("arrow.triangle.2.circlepath.camera","Selfie"){model.camera("selfie")};control("flashlight.on.fill","Light"){model.camera("light")} }.disabled(!model.ready)
            } else if model.phoneCall==nil && model.status?.phone_visible==true {
                HStack(spacing:8){control("chevron.left","Left"){model.button("LEFT")};control("chevron.up","Up"){model.button("UP")};control("checkmark.circle","Select"){model.button("A")};control("chevron.down","Down"){model.button("DOWN")};control("chevron.right","Right"){model.button("RIGHT")}}.disabled(!model.ready)
                if model.status?.canPage == true {
                    let pages = model.status?.swipe_pages == true
                    HStack(spacing:12){control("chevron.backward.2",pages ? "Previous page" : "LB"){model.button("LB")};control("chevron.forward.2",pages ? "Next page" : "RB"){model.button("RB")}}.disabled(!model.ready)
                }
            }
            if model.connected && model.phoneCall==nil { HStack{Button {model.button("B")}label:{Label("Back",systemImage:"arrow.uturn.backward")}.disabled(!model.ready);Spacer();Button {model.stow()}label:{Label("Stow",systemImage:"lock.fill")}}.buttonStyle(.bordered).padding(.horizontal,18) }
    }

    private func performBack() {
        guard model.ready else { return }
        if model.status?.camera == true { model.camera("exit") }
        else { model.button("B") }
    }

    private func handlePhoneDrag(_ v:DragGesture.Value,width:CGFloat,height:CGFloat,end:Bool) {
        guard width > 0, height > 0 else { return }
        let start = CGPoint(x:v.startLocation.x/width,y:v.startLocation.y/height)
        let point = CGPoint(x:v.location.x/width,y:v.location.y/height)
        // The edge is reserved before sending any touch-down to the game.
        if PhoneEdgeSwipe.reserves(startX:v.startLocation.x) {
            if !end {
                if edgeSwipe == nil {
                    edgeSwipe = PhoneEdgeSwipe(route:model.ready ? (model.status?.route ?? 0) : 0,
                                               camera:model.status?.camera == true)
                }
                return
            }
            defer { edgeSwipe=nil }
            guard let edge=edgeSwipe, model.ready, let status=model.status,
                  edge.matches(route:status.route,camera:status.camera == true) else { return }
            switch PhoneEdgeSwipe.outcome(dx:v.translation.width,dy:v.translation.height) {
            case .back: performBack()
            case .tap:
                // Preserve taps near the edge; never turn a failed swipe into a tap.
                if !edge.camera {
                    model.tap(start,start:start,end:false)
                    model.tap(point,start:start,end:true)
                }
            case .ignore: break
            }
            return
        }
        edgeSwipe=nil
        model.tap(point,start:start,end:end)
    }

    func control(_ icon:String,_ title:String,action:@escaping()->Void)->some View { Button(action:action){Image(systemName:icon).font(.title3).frame(width:43,height:38)}.buttonStyle(.bordered).accessibilityLabel(title) }
    private func clearDraft() {
        link = ""
        address = ""
        token = ""
        pin = ""
        manual = false
        showConfirmation = false
    }

    private func submitPairing() {
        let enteredLink = manual ? "" : link
        let target = address
        let enteredToken = token
        let enteredPin = pin
        Task {
            let success = await model.pair(base: target, token: enteredToken, pin: enteredPin, link: enteredLink)
            if success { setup = false }
        }
    }

    var setupView: some View {
        NavigationStack {
            Form {
                Section {
                    Picker("Mode", selection: $manual) {
                        Text("Pairing link").tag(false)
                        Text("Manual").tag(true)
                    }
                    .pickerStyle(.segmented)

                    if manual {
                        TextField("PC address with port", text: $address)
                            .keyboardType(.URL)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        SecureField("Token", text: $token)
                        SecureField("PIN", text: $pin)
                    } else {
                        Text("On the PC, choose Pair Android securely. Open the QR with Camera or paste the private link below.")
                        SecureField("Private pairing link", text: $link)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        if !link.isEmpty && proposal == nil {
                            Text("Use a complete, fresh link from your PC.").foregroundStyle(.orange)
                        }
                    }

                    if let base = proposedBase {
                        Text(base.absoluteString).font(.system(.callout, design: .monospaced))
                        if base.scheme == "http" {
                            Label("Unencrypted. Use only on a trusted private network.", systemImage: "exclamationmark.triangle")
                                .foregroundStyle(.orange)
                        } else if !manual, let cert = proposal?.certificate {
                            Label("Encrypted connection", systemImage: "lock.fill")
                            Text("Certificate · " + String(cert.prefix(12))).font(.caption.monospaced())
                        }
                    }
                    if model.busy {
                        ProgressView("Checking PC…")
                    } else {
                        Button("Review and pair") { showConfirmation = true }.disabled(!canPair)
                    }
                    Text(model.message).font(.caption).foregroundStyle(.secondary)
                } header: {
                    Text("Pair a PC")
                } footer: {
                    Text("Pair only with your own PC. Confirm the address before continuing. Each new pairing is saved after the connection check.")
                }
                if !model.saved.entries.isEmpty {
                    Section {
                        ForEach(model.saved.entries) { pc in
                            SavedPCRow(pc: pc, setup: $setup)
                        }
                    } header: {
                        Text("Saved PCs")
                    } footer: {
                        Text("Forget removes only this iPhone’s copy. Revoke access in Paired devices on the PC.")
                    }
                }
                Section("Phone") {
                    Toggle("Immersive display", isOn: $immersivePhone)
                    Text("Swipe right from the left edge for Back. Tap ••• for controls and settings.").font(.caption)
                    Picker("Camera guides", selection: $cameraGuideRaw) {
                        ForEach(CameraGuide.allCases, id: \.rawValue) { guide in
                            Text(guide.label).tag(guide.rawValue)
                        }
                    }
                    Toggle("Sounds and ringtones", isOn: $model.soundEnabled)
                    Toggle("Story calls on iPhone", isOn: $model.storyCallEnabled)
                    Toggle("Start calls on speakerphone", isOn: $model.storyCallSpeakerDefault)
                        .disabled(!model.storyCallEnabled)
                    Toggle("Lock screen calls & Live Activities", isOn: $model.lockScreenAlertsEnabled)
                    Toggle("Vibration", isOn: $model.vibrationEnabled)
                    Button("Review permissions") {
                        setup = false
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                            showOnboarding = true
                        }
                    }
                    Text("Calls and notifications are active while iFruit is open. Pairing credentials stay in this iPhone’s Keychain.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            .disabled(model.busy)
            .navigationTitle("Settings")
            .confirmationDialog("Pair with " + (proposedBase?.absoluteString ?? "this PC") + "?",
                                isPresented: $showConfirmation, titleVisibility: .visible) {
                Button("Pair") { submitPairing() }.disabled(!canPair || model.busy)
                Button("Cancel", role: .cancel) {}
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { setup = false }.disabled(model.busy)
                }
            }
            .interactiveDismissDisabled(model.busy)
        }
        .overlay {
            if let call = model.storyCall, call.isRinging {
                StoryCallView(call: call).background(Color.black.ignoresSafeArea())
            }
        }
    }
}

private struct StoryCallView: View {
    @EnvironmentObject var model: Companion
    let call: StoryCall

    private var route: String {
        if call.onOtherPhone { return "On another phone" }
        if model.storyCallOnPhone, let output = model.storyOutput { return output.rawValue }
        return model.storyPending ? "Connecting…" : "Playing on PC"
    }

    var body: some View {
        GeometryReader { geo in
            let compact = geo.size.height < 420
            ScrollView {
                VStack(spacing: compact ? 12 : 24) {
                    Text(call.isRinging ? "Incoming story call" : "Story call")
                        .font(.subheadline.weight(.medium)).foregroundStyle(.cyan)
                    if !compact {
                        Group {
                            if let image = model.storyCallPortrait {
                                Image(uiImage: image).resizable().scaledToFill()
                            } else {
                                Image(systemName: call.isRinging ? "phone.waveform.fill" : "phone.fill")
                                    .font(.system(size: 52)).foregroundStyle(.cyan)
                            }
                        }
                        .frame(width: 132, height: 132)
                        .background(Color.cyan.opacity(0.18), in: Circle()).clipShape(Circle())
                        .accessibilityHidden(true)
                    }
                    Text(call.name).font(.largeTitle.bold()).multilineTextAlignment(.center).lineLimit(2)
                    if call.isConnected {
                        TimelineView(.periodic(from: .now, by: 1)) { _ in
                            let seconds = model.storyCallElapsedSeconds()
                            Text(String(format: "%02d:%02d · %@", seconds / 60, seconds % 60, route))
                                .monospacedDigit().foregroundStyle(.secondary)
                        }
                    } else {
                        Text(model.storyPending ? "Waiting for the game…" : "Answer on this iPhone")
                            .foregroundStyle(.secondary)
                    }
                    if let error = model.storyError {
                        Text(error).font(.callout).multilineTextAlignment(.center).foregroundStyle(.orange)
                    }
                    HStack(spacing: 24) {
                        if call.isRinging {
                            control("Decline", "phone.down.fill", .red) { model.storyCallAction(.decline, for: call) }
                                .disabled(!call.allows(.decline))
                            control("Earpiece", "phone.fill", .blue) { model.answerStoryCall(for: call, speaker: false) }
                                .disabled(!call.allows(.answer))
                            control("Speaker", "speaker.wave.3.fill", .green) { model.answerStoryCall(for: call, speaker: true) }
                                .disabled(!call.allows(.answer))
                        } else if !call.onOtherPhone {
                            if model.storyCallOnPhone {
                                control("Speaker", "speaker.wave.3.fill", model.storyCallSpeaker ? .green : Color(white: 0.22)) {
                                    model.toggleStoryCallSpeaker(for: call)
                                }.accessibilityValue(model.storyCallSpeaker ? "On" : "Off")
                            }
                            control(model.storyCallOnPhone ? "PC audio" : "iPhone",
                                    model.storyCallOnPhone ? "desktopcomputer" : "iphone", Color(white: 0.22)) {
                                model.toggleStoryCallPcAudio(for: call)
                            }
                            control("End", "phone.down.fill", .red) { model.storyCallAction(.hangup, for: call) }
                                .disabled(!call.allows(.hangup))
                        }
                    }.disabled(model.storyPending)
                }
                .padding(12)
                .frame(maxWidth: .infinity, minHeight: geo.size.height)
            }.scrollBounceBehavior(.basedOnSize)
        }
    }

    private func control(_ label: String, _ icon: String, _ color: Color, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 8) {
                Image(systemName: icon).font(.title2).frame(width: 64, height: 64)
                    .background(color, in: Circle())
                Text(label).font(.caption)
            }.foregroundStyle(.white)
        }.buttonStyle(.plain)
    }
}

private struct SavedPCRow: View {
    @EnvironmentObject var model: Companion
    let pc: SavedPC
    @Binding var setup: Bool
    @State private var name = ""
    @State private var editing = false
    @State private var forgetting = false

    var body: some View {
        let current = model.saved.selected == pc.id
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(pc.name).font(.headline)
                if current { Label("Selected", systemImage: "checkmark").font(.caption) }
            }
            Text(pc.pairing.base.absoluteString).font(.caption.monospaced())
            if pc.pairing.base.scheme == "http" {
                Label("Unencrypted", systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
            }
            if let reference = pc.pairing.reference {
                LabeledContent("Device reference", value: reference)
            }
            HStack(spacing: 20) {
                Button(current ? "Reconnect" : "Connect") {
                    Task {
                        if await model.switchPC(pc.id) { setup = false }
                    }
                }
                Button("Rename") {
                    name = pc.name
                    editing = true
                }
                Button("Forget", role: .destructive) { forgetting = true }
            }
            .buttonStyle(.borderless)
        }
        .alert("Rename PC", isPresented: $editing) {
            TextField("PC name", text: $name)
            Button("Save") { model.editPC(pc.id, name: name) }
            Button("Cancel", role: .cancel) {}
        }
        .confirmationDialog("Forget " + pc.name + " on this iPhone?",
                            isPresented: $forgetting, titleVisibility: .visible) {
            Button("Forget", role: .destructive) { model.editPC(pc.id, name: nil) }
            Button("Cancel", role: .cancel) {}
        }
    }
}

private struct PermissionOnboardingSheet: View {
    @Binding var isPresented: Bool
    @State private var stepIndex = 0
    private let steps = OnboardingPolicy.defaultSteps

    var body: some View {
        NavigationStack {
            let step = steps[min(stepIndex, steps.count - 1)]
            let copy = OnboardingPolicy.copy(for: step, index: stepIndex + 1, total: steps.count)
            VStack(spacing: 22) {
                Spacer()
                Image(systemName: icon(for: step))
                    .font(.system(size: 56, weight: .light))
                    .foregroundStyle(.cyan)
                Text(copy.title)
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                Text(copy.message)
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 12)
                Spacer()
                Button(copy.positiveLabel) {
                    request(step)
                }
                .buttonStyle(.borderedProminent)
                .tint(.cyan)
                .foregroundStyle(.black)
                .controlSize(.large)
                .frame(maxWidth: .infinity)
                Button("Not now") {
                    advance()
                }
                .buttonStyle(.borderless)
                .padding(.bottom, 12)
            }
            .padding(24)
            .navigationTitle("Quick Setup")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Skip") { isPresented = false }
                }
            }
        }
        .interactiveDismissDisabled()
    }

    private func icon(for step: OnboardingStep) -> String {
        switch step {
        case .localNetwork: return "wifi"
        case .notifications: return "bell.badge.fill"
        case .camera: return "qrcode.viewfinder"
        }
    }

    private func request(_ step: OnboardingStep) {
        switch step {
        case .localNetwork:
            Task {
                _ = await LanBrowser.discoverOnce()
                await MainActor.run { advance() }
            }
        case .notifications:
            UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in
                DispatchQueue.main.async { advance() }
            }
        case .camera:
            AVCaptureDevice.requestAccess(for: .video) { _ in
                DispatchQueue.main.async { advance() }
            }
        }
    }

    private func advance() {
        if stepIndex + 1 < steps.count {
            stepIndex += 1
        } else {
            isPresented = false
        }
    }
}

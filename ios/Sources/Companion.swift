// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import UIKit

@MainActor final class Companion: ObservableObject {
    private let vault: Vault
    @Published private(set) var saved = SavedPCs()
    private var loaded = false
    var pairing: Pairing? { saved.current }

    init(vault: Vault = .standard) {
        self.vault = vault
        loadSaved()
    }

    private func loadSaved() {
        do {
            saved = try vault.load()
            loaded = true
        } catch {
            message = "Could not read saved PCs. Unlock this iPhone and try again."
        }
    }
    @Published var status: Status?
    @Published var frame: VideoFrame?
    @Published var message = "Disconnected"
    @Published var busy = false
    @Published var connected = false
    @Published var notice: Status.Notice?
    @Published private(set) var phoneCall: PhoneCall?
    @Published private(set) var storyCall: StoryCall?
    @Published private(set) var storyCallPortrait: UIImage?
    @Published private(set) var storyOutput: StoryCallAudioPlayer.Output?
    @Published private(set) var storyError: String?
    @Published private var storyRequest: StoryCallRequest?
    var storyPending: Bool { storyRequest != nil }
    var storyCallOnPhone: Bool { storyOutput != nil && storyCall?.audio_owned == true }
    var storyCallSpeaker: Bool { storyOutput == .speaker }
    @Published private(set) var callPending = false
    @Published var storyCallEnabled = UserDefaults.standard.object(forKey:"storyCallEnabled") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(storyCallEnabled, forKey:"storyCallEnabled")
            pushStoryCallReady()
            if !storyCallEnabled { stopStoryCall() }
        }
    }
    @Published var storyCallSpeakerDefault = UserDefaults.standard.object(forKey:"storyCallSpeakerDefault") as? Bool ?? true {
        didSet { UserDefaults.standard.set(storyCallSpeakerDefault, forKey:"storyCallSpeakerDefault") }
    }
    @Published var lockScreenAlertsEnabled = UserDefaults.standard.object(forKey:"lockScreenAlertsEnabled") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(lockScreenAlertsEnabled, forKey:"lockScreenAlertsEnabled")
            if !lockScreenAlertsEnabled { liveActivity.endAll() }
        }
    }
    @Published var soundEnabled = UserDefaults.standard.object(forKey:"phoneSounds") as? Bool ?? true {
        didSet { UserDefaults.standard.set(soundEnabled,forKey:"phoneSounds"); if !soundEnabled { phoneAudio.stop() } }
    }
    @Published var vibrationEnabled = UserDefaults.standard.object(forKey:"phoneVibration") as? Bool ?? true {
        didSet { UserDefaults.standard.set(vibrationEnabled,forKey:"phoneVibration") }
    }
    @Published var liveActivityEnabled = UserDefaults.standard.object(forKey:"liveActivityEnabled") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(liveActivityEnabled, forKey:"liveActivityEnabled")
            if !liveActivityEnabled { liveActivity.endAll() }
        }
    }
    private let liveActivity = LiveActivityManager()
    private var liveOfferKey = ""
    private var liveOfferStartedMs: Int64 = 0
    private var liveDrivePeakMeters = 0
    private var lifecycle = CompanionLifecycle()
    private var foreground: Bool { lifecycle.foreground }
    private var tracker = CallTracker()
    private var pendingCallID: Int?
    private var videoID = UUID()
    private let phoneAudio = PhoneAudio()
    private var storyReady = false
    private var storyPlayer: StoryCallAudioPlayer?
    private var storyPlayerID = UUID()
    private var storyLease: StoryAudioLease?
    private var storyWatch: Task<Void, Never>?
    private var storyPortraitTask: Task<Void, Never>?
    private var storyExpires: TimeInterval = 0
    private var storyCallConnectedAt: TimeInterval = 0
    private var api: API?
    private var socket: URLSessionWebSocketTask?
    private var socketSession: URLSession?
    private var socketReader: Task<Void,Never>?
    @Published private var socketReady = false
    private var video: VideoStream?
    private var poll: Task<Void,Never>?
    private var connectionID = UUID()
    private var lastLanRecovery: TimeInterval = 0
    private var consecutivePollFailures = 0
    private var lastStatus: TimeInterval=0
    private var lastNotice = 0
    private var gestureRoute: UInt32?
    private var gestureBlocked = false
    private var contact: (route:UInt32,x:Double,y:Double)?
    private var inputTask: Task<Void,Never>?
    private var waitingInput = false
    private var cameraDrag: CameraDrag?

    func pair(base: String, token: String, pin: String, link: String) async -> Bool {
        await checkAndSelect {
            if !link.isEmpty { return try await API.redeem(PairLink.parse(link)) }
            let pc = Pairing(base: try Pairing.endpoint(base), token: token, pin: pin)
            try pc.validate()
            return pc
        }
    }

    func switchPC(_ id: UUID) async -> Bool {
        guard let pc = saved.entries.first(where: { $0.id == id }) else { return false }
        return await checkAndSelect { pc.pairing }
    }

    private func checkAndSelect(_ candidate: () async throws -> Pairing) async -> Bool {
        guard !busy && foreground else { return false }
        if !loaded { loadSaved() }
        guard loaded else { return false }
        busy = true
        defer { busy = false }
        disconnect()
        let attempt = connectionID
        do {
            let p = try await candidate()
            let check = API(p)
            do { _ = try await check.status() }
            catch let error as URLError where [.networkConnectionLost, .timedOut].contains(error.code) {
                // Retry only the read, never the one-time code.
                _ = try await check.status()
            }
            guard attempt == connectionID, foreground, !Task.isCancelled else { return false }
            var next = saved
            try next.select(p)
            try vault.save(next)
            saved = next
            connect()
            return true
        } catch {
            guard attempt == connectionID else { return false }
            message = error is PairingRejected ? "Pairing rejected. Get a fresh code on the PC." :
                (error as? ProtocolError)?.message ?? "Could not connect. Check Wi-Fi, the PC address and its certificate."
            return false
        }
    }
    func connect() {
        guard foreground, let p = pairing else { return }
        lifecycle.requestConnection()
        suspendTransport()
        let selectedID = saved.selected
        let a = API(p) { [weak self] spki in
            Task { @MainActor in
                guard let self, let selectedID, self.saved.selected == selectedID else { return }
                if self.saved.entries.first(where: { $0.id == selectedID })?.pairing.spkiFingerprint != spki {
                    self.saved.recordSPKI(selectedID, spki: spki)
                    try? self.vault.save(self.saved)
                }
            }
        }
        api=a;connected=true;message="Connecting…";consecutivePollFailures=0
        let id=connectionID
        poll=Task { [weak self] in
            while !Task.isCancelled {
                do {
                    let s=try await a.status();guard let self,self.connectionID==id else{return}
                    self.consecutivePollFailures = 0
                    let now=ProcessInfo.processInfo.systemUptime
                    if !self.socketReady { self.applyStatus(s, call:nil, fromSocket:false) }
                    else if now-self.lastStatus > 1 {
                        // HTTP is only a freshness check; never authorizes a call.
                        if s.route == self.status?.route, s.ready == self.status?.ready { self.lastStatus=now }
                        else { self.closeSocket() }
                    }
                    if self.tracker.live(now:now)==nil { self.phoneCall=nil }
                    if self.socket==nil && s.ws == true { self.openSocket(p,id:id) }
                } catch is PairingRejected {
                    guard let self, self.connectionID == id else { return }
                    self.disconnect()
                    self.message = "Pairing rejected. Get a fresh code on the PC."
                    return
                } catch {
                    guard let self,self.connectionID==id else{return}
                    self.consecutivePollFailures += 1
                    self.status=nil;self.stopVideo();self.closeSocket();self.message="Connection lost. Retrying…"
                    if self.consecutivePollFailures >= 2,
                       let activeID = self.saved.selected,
                       LanDiscovery.isLanAutoDiscoverable(p.base),
                       ProcessInfo.processInfo.systemUptime - self.lastLanRecovery >= 8 {
                        self.lastLanRecovery = ProcessInfo.processInfo.systemUptime
                        let identity = SavedEndpointIdentity(
                            isHTTPS: true,
                            certFingerprintSHA256: p.certificate ?? "",
                            spkiFingerprintSHA256: p.spkiFingerprint ?? "",
                            hostID: p.hostID ?? ""
                        )
                        let candidates = await LanBrowser.discoverOnce()
                        if let resolved = LanDiscovery.resolve(saved: identity, candidates: candidates),
                           (resolved.url != p.base || resolved.requiresCertRotation) {
                            var candidate = p
                            candidate.base = resolved.url
                            candidate.certificate = resolved.leafCertFingerprint
                            if !resolved.spkiFingerprint.isEmpty { candidate.spkiFingerprint = resolved.spkiFingerprint }
                            if !resolved.hostID.isEmpty { candidate.hostID = resolved.hostID }
                            if (try? await API(candidate).status()) != nil,
                               self.connectionID == id, self.saved.selected == activeID {
                                try? self.saved.updateRecoveredHost(
                                    activeID, newBase: resolved.url,
                                    newCertificate: resolved.leafCertFingerprint,
                                    spki: resolved.spkiFingerprint, hostID: resolved.hostID
                                )
                                try? self.vault.save(self.saved)
                                self.connect()
                                return
                            }
                        }
                    }
                }
                try? await Task.sleep(nanoseconds:500_000_000)
            }
        }
    }
    private func applyStatus(_ s:Status, call prompt:PhoneCall?, fromSocket:Bool) {
        if let gestureRoute, gestureRoute != s.route || !s.ready || (status?.camera == true) != (s.camera == true) {
            cancelContact()
        }
        status=s; lastStatus=ProcessInfo.processInfo.systemUptime
        message=s.game_hooked==true ? "Connected" : "Waiting for game"
        if let n=s.notice,n.id>0,n.id != lastNotice {
            lastNotice=n.id; notice=n
            if !fromSocket && foreground && vibrationEnabled { UINotificationFeedbackGenerator().notificationOccurred(.success) }
        } else if s.notice == nil { notice=nil }
        if fromSocket {
            pushStoryCallReady()
            handleStoryCallStatus(s.story_call)
            let previous=phoneCall
            tracker.update(foreground && s.game_hooked==true && s.standby_notices==true && s.viewer==false && s.ws==true ? prompt : nil,now:lastStatus)
            phoneCall=tracker.live(now:lastStatus)
            if let phoneCall, phoneCall.id != previous?.id {
                pendingCallID=nil;callPending=false
            }
            if phoneCall == nil { callPending=false;pendingCallID=nil }
            lifecycle.handoff.update(s, prompt: phoneCall, now: lastStatus)
        }
        // A standby WebSocket must not create an MJPEG viewer: the host only
        // exposes call prompts when nobody owns the live stream.
        if s.phone_visible != true || s.stowing==true || s.call_handoff==true || phoneCall != nil || storyCall != nil || lifecycle.handoff.waiting {
            stopVideo()
        } else if socketReady, foreground, video==nil, let p=pairing {
            openVideo(p,id:connectionID)
        }
        publishLiveActivity()
    }
    private func publishLiveActivity() {
        guard lockScreenAlertsEnabled && liveActivityEnabled else {
            liveActivity.endAll()
            return
        }
        let nowMs = Int64(ProcessInfo.processInfo.systemUptime * 1000)
        let callIn: LiveCallInput?
        if let sc = storyCall {
            callIn = LiveCallInput(
                active: true,
                caller: sc.name,
                phase: sc.phase == .connected ? "connected" : "ringing",
                canAnswer: sc.can_answer == true,
                canDecline: sc.can_decline == true,
                canHangup: sc.can_hangup == true
            )
        } else if let pc = phoneCall {
            callIn = LiveCallInput(
                active: true,
                caller: pc.name,
                phase: pc.phase == .connected ? "connected" : "ringing",
                canAnswer: pc.phase == .ringing,
                canDecline: pc.phase == .ringing,
                canHangup: pc.phase == .connected
            )
        } else {
            callIn = nil
        }
        let offerIn: LiveOfferInput?
        if let off = status?.phone_offer, let rem = off.remaining_ms, rem.isFinite, rem > 0 {
            let appName = (off.app ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let dealName = (off.name ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            let title: String
            if appName.isEmpty { title = dealName }
            else if dealName.isEmpty { title = appName }
            else { title = "\(appName): \(dealName)" }
            let key = "\(off.id ?? 0):\(title)"
            if key != liveOfferKey {
                liveOfferKey = key
                liveOfferStartedMs = nowMs
            }
            offerIn = LiveOfferInput(
                active: true,
                title: title,
                startedAtMs: liveOfferStartedMs,
                expiresAtMs: nowMs + Int64(rem)
            )
        } else {
            liveOfferKey = ""
            liveOfferStartedMs = 0
            offerIn = nil
        }
        let driveIn: LiveDriveInput?
        if let dr = status?.drive, dr.vehicle == true, (dr.remaining_ms.map { $0 > 0 } ?? true) {
            let rawDist: Double?
            if let r = dr.road_m, r.isFinite, r >= 5, r < 100_000 { rawDist = r }
            else if let d = dr.distance, d.isFinite, d >= 0, d < 100_000 { rawDist = d }
            else { rawDist = nil }
            if let dist = rawDist {
                let etaMeters = Int(dist.rounded())
                if etaMeters > liveDrivePeakMeters { liveDrivePeakMeters = etaMeters }
                let turnText: String
                switch (dr.turn ?? "").lowercased() {
                case "left": turnText = "Turn left"
                case "right": turnText = "Turn right"
                case "keep_left": turnText = "Keep left"
                case "keep_right": turnText = "Keep right"
                case "u_turn": turnText = "U-turn"
                default: turnText = (dr.turn ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                }
                driveIn = LiveDriveInput(
                    active: true,
                    maneuver: turnText,
                    etaMeters: etaMeters,
                    totalMeters: liveDrivePeakMeters,
                    etaSeconds: -1
                )
            } else {
                liveDrivePeakMeters = 0
                driveIn = nil
            }
        } else {
            liveDrivePeakMeters = 0
            driveIn = nil
        }
        let state = LiveActivityReducer.reduce(call: callIn, offer: offerIn, drive: driveIn, nowMs: nowMs)
        let pcName = saved.entries.first(where: { $0.id == saved.selected })?.name ?? "iFruit PC"
        liveActivity.update(state: state, pcName: pcName, nowMs: nowMs)
    }
    private func stopVideo() {
        cancelContact(); videoID=UUID(); video?.stop();video=nil;frame=nil
    }
    private func openVideo(_ p:Pairing,id:UUID) {
        let vID=UUID();videoID=vID
        let v=VideoStream(pairing:p, onFrame:{[weak self] f in Task{@MainActor in guard let self,self.connectionID==id,self.videoID==vID else{return};self.frame=f}}, onEnd:{[weak self] in Task{@MainActor in guard let self,self.connectionID==id,self.videoID==vID else{return};self.video=nil;self.frame=nil;self.cancelContact()}})
        video=v;do{try v.start(p)}catch{video=nil}
    }
    func setForeground(_ active: Bool, settingsOpen: Bool) {
        if active && !loaded { loadSaved() }
        switch lifecycle.update(active: active, paired: pairing != nil, connected: connected,
                                settingsOpen: settingsOpen, busy: busy) {
        case .suspend: suspendTransport()
        case .connect: connect()
        case .none: break
        }
    }
    func callAction(_ action:PhoneCall.Action) {
        let now=ProcessInfo.processInfo.systemUptime
        guard foreground,socketReady,storyCall==nil,video==nil,status?.viewer==false,
              let prompt=tracker.live(now:now),pendingCallID != prompt.id,
              let task=socket,let json=prompt.command(action) else{return}
        pendingCallID=prompt.id;callPending=true
        let id=connectionID,previous=inputTask
        inputTask=Task { [weak self] in
            await previous?.value
            guard let self,!Task.isCancelled,self.connectionID==id,self.socket===task,self.socketReady,
                  self.foreground,self.storyCall==nil,self.video==nil,self.status?.viewer==false,
                  let live=self.tracker.live(now:ProcessInfo.processInfo.systemUptime),
                  live.id==prompt.id,live.revision==prompt.revision,live.phase==prompt.phase else {
                if let self,self.connectionID==id,self.pendingCallID==prompt.id { self.pendingCallID=nil;self.callPending=false };return
            }
            do { try await task.send(.string(json)) }
            catch { if self.socket===task { self.closeSocket() } }
        }
    }
    private func openSocket(_ p:Pairing,id:UUID) {
        do {
            let request = try p.socketRequest()
            let delegate = RelayDelegate(base: p.base, certificate: p.certificate)
            let session = URLSession(configuration: RelayDelegate.configuration(), delegate: delegate, delegateQueue: nil)
            let task=session.webSocketTask(with:request);task.maximumMessageSize=256*1024
            socketSession=session;socket=task;task.resume()
            socketReader=Task { [weak self] in
                do {
                    while !Task.isCancelled {
                        let m=try await task.receive()
                        guard let self,self.connectionID==id,self.socket===task else{return}
                        if case .data(let raw) = m {
                            if self.storyLease != nil, let pkt = StoryCallAudioPacket.parse(raw),
                               self.storyLease?.accepts(pkt) == true {
                                self.storyPlayer?.enqueue(pkt)
                            }
                            continue
                        }
                        guard case .string(let value)=m,let data=value.data(using:.utf8),
                              let json=try JSONSerialization.jsonObject(with:data) as? [String:Any] else{continue}
                        if json["t"] as? String == "status" {
                            let s=try JSONDecoder().decode(Status.self,from:data)
                            var prompt:PhoneCall?
                            if let obj=json["phone_call"],let encoded=try? JSONSerialization.data(withJSONObject:obj,options:[.fragmentsAllowed]) {
                                prompt=try? JSONDecoder().decode(PhoneCall.self,from:encoded)
                            }
                            self.socketReady=true
                            self.applyStatus(s,call:prompt,fromSocket:true)
                        } else if json["t"] as? String == "phone_sound" {
                            if self.storyCall == nil, let sound=try? JSONDecoder().decode(PhoneSound.self,from:data) {
                                self.phoneAudio.play(sound,active:self.foreground,standby:self.video==nil && self.phoneCall==nil && !self.lifecycle.handoff.waiting,audio:self.soundEnabled,haptics:self.vibrationEnabled)
                            }
                        } else if json["t"] as? String == "phone_ring_stop" {
                            if let ringID=json["id"] as? Int { self.phoneAudio.stopRing(ringID) }
                        } else if json["t"] as? String == "error" {
                            if json["command"] as? String == "story_call" {
                                self.storyCommandRejected(reason: json["error"] as? String)
                                continue
                            }
                            self.message="The game declined that input.";if json["command"] as? String == "phone_call" { self.callPending=false;self.pendingCallID=nil }
                            self.cancelContact()
                        }
                    }
                } catch {
                    guard let self,self.connectionID==id,self.socket===task else{return}
                    self.closeSocket()
                }
            }
        } catch { message="Controls unavailable." }
    }
    private func closeSocket(){
        if gestureRoute != nil {gestureBlocked=true}; contact=nil;cameraDrag=nil;socketReady=false
        storyReady = false
        stopStoryCall()
        tracker=CallTracker();phoneCall=nil;callPending=false;pendingCallID=nil;phoneAudio.stop();stopVideo()
        socketReader?.cancel();socketReader=nil
        inputTask?.cancel();inputTask=nil
        socket?.cancel(with:.goingAway,reason:nil);socket=nil
        socketSession?.invalidateAndCancel();socketSession=nil
    }
    var ready: Bool {
        guard foreground,storyCall==nil,phoneCall==nil,socketReady,let s=status,let f=frame,s.ready,s.route==f.route else{return false}
        let now=ProcessInfo.processInfo.systemUptime
        return now-lastStatus<2.0 && now-f.stamp<1.8
    }
    private func call(_ path:String,_ values:[String:String],route:UInt32?=nil) {
        guard foreground,socketReady,let task=socket else{return};let id=connectionID;let previous=inputTask
        let sentAt=ProcessInfo.processInfo.systemUptime
        var command:[String:Any]=["t":String(path.split(separator:"/").last ?? "")]
        for (k,v) in values {
            if ["x","y","dx","dy"].contains(k),let n=Double(v) {command[k]=n}
            else if ["ms","down","cancel"].contains(k),let n=Int(v) {command[k]=n}
            else {command[k]=v}
        }
        if let route {command["route_id"]=route}
        guard let data=try? JSONSerialization.data(withJSONObject:command),let json=String(data:data,encoding:.utf8) else{return}
        inputTask=Task { [weak self] in
            await previous?.value
            guard !Task.isCancelled,let self,self.foreground,self.connectionID==id,self.socket===task,self.socketReady else{return}
            if values["cancel"] != "1" {
                guard self.storyCall == nil else { return }
                guard ProcessInfo.processInfo.systemUptime-sentAt<0.7 else{self.closeSocket();return}
                if let route, !self.ready || self.status?.route != route { self.closeSocket();return }
            }
            do { try await task.send(.string(json)) } catch {if self.socket===task {self.closeSocket();self.message="Controls disconnected."}}
        }
    }
    var awaitingResume: Bool { lifecycle.handoff.waiting && status?.phone_visible == true }
    var canWake: Bool {
        guard foreground, connected, socketReady, let s = status, s.game_hooked == true, phoneCall == nil, storyCall == nil,
              ProcessInfo.processInfo.systemUptime - lastStatus < 2 else { return false }
        return !lifecycle.handoff.waiting || lifecycle.handoff.canResume(s)
    }
    func wake(){
        guard canWake, let s = status else { return }
        lifecycle.handoff = CallHandoff()
        if s.phone_visible == true { applyStatus(s,call:nil,fromSocket:false) } else { call("/api/unlock",[:]) }
    }
    func stow(){ guard storyCall==nil,phoneCall==nil else{return};cancelContact();call("/api/lock",[:]);stopVideo() }
    func disconnect(){
        lifecycle.disconnect()
        suspendTransport()
    }
    private func suspendTransport() {
        // Closing the socket retires its host-side touch even when iOS cancelled
        // the gesture without an onEnded callback. Never replay queued commands.
        connectionID = UUID()
        poll?.cancel()
        poll = nil
        closeSocket()
        gestureRoute = nil
        gestureBlocked = false
        waitingInput = false
        api = nil
        connected = false
        status = nil
        message = "Disconnected"
        notice = nil
        lastNotice = 0
        liveOfferKey = ""
        liveOfferStartedMs = 0
        liveDrivePeakMeters = 0
        liveActivity.endAll()
    }
    func editPC(_ id: UUID, name: String?) {
        guard loaded, !busy, saved.entries.contains(where: { $0.id == id }) else { return }
        do {
            var next = saved
            if let name { try next.rename(id, to: name) }
            else { next.forget(id) }
            try vault.save(next)
            if next.selected != saved.selected { disconnect() }
            saved = next
        } catch {
            message = (error as? ProtocolError)?.message ?? "Could not update saved PCs."
        }
    }
    func button(_ btn:String){
        guard ready,let s=status,s.allowsButton(btn) else{return}
        call("/api/input",["btn":btn,"ms":"55"],route:s.route);if vibrationEnabled { UISelectionFeedbackGenerator().selectionChanged() }
    }
    func camera(_ action:String){ guard ready,let s=status,s.camera==true,["take","selfie","light","zoom_in","zoom_out","exit"].contains(action) else{return};call("/api/camera",["action":action],route:s.route) }
    func tap(_ point:CGPoint, start:CGPoint, end:Bool){
        defer { if end {gestureRoute=nil;gestureBlocked=false;cameraDrag=nil} }
        guard !gestureBlocked,ready,let s=status else {cancelContact(); if !end {gestureBlocked=true};return}
        if gestureRoute == nil {
            if end {return}
            gestureRoute=s.route
            if s.camera == true { cameraDrag = CameraDrag(start: start) }
        }
        guard gestureRoute==s.route else {cancelContact();gestureBlocked=true;return}
        if s.camera == true {
            if let delta = cameraDrag?.move(to: point, now: ProcessInfo.processInfo.systemUptime, end: end) {
                call("/api/look", ["dx": String(delta.dx), "dy": String(delta.dy)], route: s.route)
            }
            return
        }
        guard s.touch==true,s.back_only != true,s.landscape != true else{return}
        let x=Double(max(0,min(1,point.x))),y=Double(max(0,min(1,point.y)))
        if end {
            guard let old=contact,old.route==s.route else{return};contact=nil
            call("/api/touch",["x":String(x),"y":String(y),"down":"0"],route:old.route);if vibrationEnabled && s.confirm_touch != true { UISelectionFeedbackGenerator().selectionChanged() }
        } else if contact==nil {
            contact=(s.route,x,y);call("/api/touch",["x":String(x),"y":String(y),"down":"1"],route:s.route)
        } else if let old=contact,old.route==s.route, hypot(x-old.x,y-old.y)>0.035,!waitingInput {
            contact=(s.route,x,y);waitingInput=true;call("/api/touch",["x":String(x),"y":String(y),"down":"1"],route:s.route)
            Task{ try? await Task.sleep(nanoseconds:100_000_000);waitingInput=false }
        }
    }

    private func pushStoryCallReady() {
        let enabled = foreground && socketReady && storyCallEnabled && status?.story_call_audio_supported == true
        guard enabled != storyReady else { return }
        storyReady = enabled
        // Wait for the host's advertised capability. Older hosts never see an unknown command.
        sendStoryCallJSON(#"{"t":"story_call","action":"ready","enabled":\#(enabled)}"#)
    }

    private func sendStoryCallJSON(_ json: String?, scopedTo call: StoryCall? = nil, playerID: UUID? = nil) {
        guard let json, let task = socket, socketReady else { return }
        let previous = inputTask
        let sentAt = ProcessInfo.processInfo.systemUptime
        inputTask = Task { [weak self] in
            await previous?.value
            guard let self, !Task.isCancelled, self.socket === task, self.socketReady else { return }
            if let playerID, self.storyPlayerID != playerID { return }
            if let call {
                let now = ProcessInfo.processInfo.systemUptime
                guard self.storyReady, self.storyCall?.id == call.id, self.storyCall?.phase == call.phase,
                      now < self.storyExpires, now - sentAt < 0.7 else { return }
            }
            do { try await task.send(.string(json)) }
            catch { if self.socket === task { self.closeSocket() } }
        }
    }

    private func handleStoryCallStatus(_ next: StoryCall?) {
        guard storyReady, let next, next.valid, next.audio_ready == true else {
            if storyCall != nil { stopStoryCall() }
            return
        }
        if storyCall?.id != next.id { stopStoryCall() }
        let previous = storyCall
        if let previous, next.revision < previous.revision || (previous.isConnected && next.isRinging) { return }
        storyCall = next
        storyExpires = lastStatus + Double(next.remaining_ms) / 1000
        if previous == nil {
            if next.isRinging { phoneAudio.startStoryRing(audio: soundEnabled, haptics: vibrationEnabled) }
            storyWatch = Task { [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(nanoseconds: 150_000_000)
                    guard !Task.isCancelled, let self else { return }
                    self.checkStoryCall(now: ProcessInfo.processInfo.systemUptime)
                }
            }
        }
        if next.validIcon != previous?.validIcon {
            storyPortraitTask?.cancel()
            storyCallPortrait = nil
            if let key = next.validIcon, let api {
                storyPortraitTask = Task { [weak self] in
                    guard let image = try? await api.portrait(key: key), !Task.isCancelled,
                          let self, self.storyCall?.id == next.id, self.storyCall?.validIcon == key else { return }
                    self.storyCallPortrait = image
                }
            }
        }
        // A fresh ringing status can arrive after Answer. Keep the prewarmed player
        // until the game confirms a connection, rejects it or the prompt expires.
        guard next.isConnected else { return }
        if previous?.isConnected != true {
            phoneAudio.stopStoryRing()
            storyCallConnectedAt = lastStatus - Double(next.elapsed_s ?? 0)
            storyError = nil
            if next.audio_owned == true || storyPlayer == nil {
                storyRequest = nil
            } else {
                // The game can report the new phase one tick before the audio owner.
                storyRequest = StoryCallRequest(.audio, call: next, now: lastStatus)
            }
        }
        if next.onOtherPhone || (storyLease != nil && next.audio_owned != true) {
            storyRequest = nil
            stopStoryPlayback()
        } else if storyLease == nil, let lease = StoryAudioLease(call: next, requested: storyOutput != nil, now: lastStatus) {
            storyLease = lease
            storyRequest = nil
        }
    }

    private func checkStoryCall(now: TimeInterval) {
        guard let call = storyCall else { return }
        guard now < storyExpires else { closeSocket(); return }
        switch storyRequest?.timeout(now: now) {
        case .end:
            retryStoryEnd()
        case .audio:
            if call.isConnected && call.audio_owned != true {
                stopStoryPlayback()
                storyRequest = nil
            } else {
                releaseStoryAudio()
                failStoryAction("No response from the game. Try again.")
            }
        case nil: break
        }
        // Even a rejected or timed-out hangup must keep acknowledging playback.
        if let action = storyLease?.tick(now: now) {
            if action == .release {
                releaseStoryAudio()
                storyError = "Playback stopped. Audio returned to the PC."
            } else {
                sendStoryCallJSON(call.audioCommand(action), scopedTo: call, playerID: storyPlayerID)
            }
        }
    }

    func storyCallElapsedSeconds() -> Int {
        max(0, Int(ProcessInfo.processInfo.systemUptime - storyCallConnectedAt))
    }

    func storyCallAction(_ action: StoryCall.Action, for expected: StoryCall) {
        let now = ProcessInfo.processInfo.systemUptime
        guard !storyPending, storyReady, now < storyExpires, let call = storyCall,
              call.matches(expected), let command = call.command(action) else { return }
        storyError = nil
        if action == .answer {
            prepareStoryAudio(for: call, speaker: storyCallSpeakerDefault)
        } else {
            storyRequest = StoryCallRequest(.end, call: call, now: now)
            sendStoryCallJSON(command, scopedTo: call)
        }
    }

    func answerStoryCall(for expected: StoryCall, speaker: Bool) {
        let now = ProcessInfo.processInfo.systemUptime
        guard !storyPending, storyReady, now < storyExpires, let call = storyCall,
              call.matches(expected), call.command(.answer) != nil else { return }
        storyError = nil
        prepareStoryAudio(for: call, speaker: speaker)
    }

    private func prepareStoryAudio(for requested: StoryCall, speaker: Bool? = nil) {
        phoneAudio.stop()
        storyRequest = StoryCallRequest(.audio, call: requested, now: ProcessInfo.processInfo.systemUptime)
        let token = UUID()
        storyPlayerID = token
        let player = StoryCallAudioPlayer { [weak self] event in
            guard let self, self.storyPlayerID == token, let call = self.storyCall,
                  call.id == requested.id else { return }
            let now = ProcessInfo.processInfo.systemUptime
            switch event {
            case .ready(let output):
                let command = requested.isRinging ? call.command(.answer) : call.audioCommand(.claim)
                guard now < self.storyExpires, self.storyRequest?.kind == .audio, let command else { self.stopStoryPlayback(); return }
                self.updateStoryOutput(output)
                self.sendStoryCallJSON(command, scopedTo: call, playerID: token)
            case .route(let output):
                self.updateStoryOutput(output)
            case .played:
                self.storyLease?.played(now: now)
            case .failed:
                self.releaseStoryAudio()
                self.failStoryAction("iPhone audio unavailable. Try again.")
            }
        }
        storyPlayer = player
        player.start(speaker: speaker ?? storyCallSpeakerDefault)
    }

    private func updateStoryOutput(_ output: StoryCallAudioPlayer.Output) {
        storyOutput = output
        UIDevice.current.isProximityMonitoringEnabled = output == .receiver
    }

    func toggleStoryCallSpeaker(for expected: StoryCall) {
        guard storyCallOnPhone, !storyPending, storyCall?.matches(expected) == true else { return }
        storyPlayer?.setSpeaker(!storyCallSpeaker)
    }

    func toggleStoryCallPcAudio(for expected: StoryCall) {
        guard let call = storyCall, call.matches(expected), call.isConnected, !call.onOtherPhone, !storyPending,
              ProcessInfo.processInfo.systemUptime < storyExpires else { return }
        storyError = nil
        if storyCallOnPhone { releaseStoryAudio() }
        else if call.audioCommand(.claim) != nil { prepareStoryAudio(for: call) }
    }

    private func releaseStoryAudio() {
        if let call = storyCall, storyPlayer != nil {
            sendStoryCallJSON(call.audioCommand(.release), scopedTo: call)
        }
        stopStoryPlayback()
    }

    private func retryStoryEnd() {
        storyRequest = nil
        storyError = "The game kept this call active. You can try again."
    }

    private func storyCommandRejected(reason: String?) {
        if reason == "call_unavailable" {
            if storyRequest?.kind == .end { retryStoryEnd(); return }
            // A late negative reply to a command cannot revoke a confirmed route.
            if storyRequest == nil || storyLease != nil { return }
        }
        failStoryAction("The game declined the request.")
    }

    private func failStoryAction(_ error: String) {
        guard let call = storyCall else { return }
        storyRequest = nil
        storyError = error
        stopStoryPlayback()
        if call.isRinging { phoneAudio.startStoryRing(audio: soundEnabled, haptics: false) }
    }

    private func stopStoryPlayback() {
        guard let player = storyPlayer else { return }
        storyPlayerID = UUID()
        storyPlayer = nil
        storyOutput = nil
        storyLease = nil
        UIDevice.current.isProximityMonitoringEnabled = false
        player.stop()
    }

    private func stopStoryCall() {
        storyWatch?.cancel()
        storyWatch = nil
        storyPortraitTask?.cancel()
        storyPortraitTask = nil
        phoneAudio.stopStoryRing()
        stopStoryPlayback()
        storyCall = nil
        storyCallPortrait = nil
        storyError = nil
        storyRequest = nil
        storyExpires = 0
        storyCallConnectedAt = 0
    }

    private func cancelContact() {
        cameraDrag = nil
        if gestureRoute != nil { gestureBlocked = true }
        if let old = contact {
            contact = nil
            call("/api/touch", ["x": String(old.x), "y": String(old.y), "down": "0", "cancel": "1"], route: old.route)
        }
    }
}

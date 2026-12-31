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
    @Published private(set) var callPending = false
    @Published var soundEnabled = UserDefaults.standard.object(forKey:"phoneSounds") as? Bool ?? true {
        didSet { UserDefaults.standard.set(soundEnabled,forKey:"phoneSounds"); if !soundEnabled { phoneAudio.stop() } }
    }
    @Published var vibrationEnabled = UserDefaults.standard.object(forKey:"phoneVibration") as? Bool ?? true {
        didSet { UserDefaults.standard.set(vibrationEnabled,forKey:"phoneVibration") }
    }
    private var lifecycle = CompanionLifecycle()
    private var foreground: Bool { lifecycle.foreground }
    private var tracker = CallTracker()
    private var pendingCallID: Int?
    private var videoID = UUID()
    private let phoneAudio = PhoneAudio()
    private var api: API?
    private var socket: URLSessionWebSocketTask?
    private var socketSession: URLSession?
    private var socketReader: Task<Void,Never>?
    @Published private var socketReady = false
    private var video: VideoStream?
    private var poll: Task<Void,Never>?
    private var connectionID = UUID()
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
        let a=API(p);api=a;connected=true;message="Connecting…"
        let id=connectionID
        poll=Task { [weak self] in
            while !Task.isCancelled {
                do {
                    let s=try await a.status();guard let self,self.connectionID==id else{return}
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
                } catch { guard let self,self.connectionID==id else{return};self.status=nil;self.stopVideo();self.closeSocket();self.message="Connection lost. Retrying…" }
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
        if s.phone_visible != true || s.stowing==true || s.call_handoff==true || phoneCall != nil || lifecycle.handoff.waiting {
            stopVideo()
        } else if socketReady, foreground, video==nil, let p=pairing {
            openVideo(p,id:connectionID)
        }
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
        guard foreground,socketReady,video==nil,status?.viewer==false,
              let prompt=tracker.live(now:now),pendingCallID != prompt.id,
              let task=socket,let json=prompt.command(action) else{return}
        pendingCallID=prompt.id;callPending=true
        let id=connectionID,previous=inputTask
        inputTask=Task { [weak self] in
            await previous?.value
            guard let self,!Task.isCancelled,self.connectionID==id,self.socket===task,self.socketReady,
                  self.foreground,self.video==nil,self.status?.viewer==false,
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
                            if let sound=try? JSONDecoder().decode(PhoneSound.self,from:data) {
                                self.phoneAudio.play(sound,active:self.foreground,standby:self.video==nil && self.phoneCall==nil && !self.lifecycle.handoff.waiting,audio:self.soundEnabled,haptics:self.vibrationEnabled)
                            }
                        } else if json["t"] as? String == "phone_ring_stop" {
                            if let ringID=json["id"] as? Int { self.phoneAudio.stopRing(ringID) }
                        } else if json["t"] as? String == "error" {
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
        tracker=CallTracker();phoneCall=nil;callPending=false;pendingCallID=nil;phoneAudio.stop();stopVideo()
        socketReader?.cancel();socketReader=nil
        inputTask?.cancel();inputTask=nil
        socket?.cancel(with:.goingAway,reason:nil);socket=nil
        socketSession?.invalidateAndCancel();socketSession=nil
    }
    var ready: Bool {
        guard foreground,phoneCall==nil,socketReady,let s=status,let f=frame,s.ready,s.route==f.route else{return false}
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
                guard ProcessInfo.processInfo.systemUptime-sentAt<0.7 else{self.closeSocket();return}
                if let route, !self.ready || self.status?.route != route { self.closeSocket();return }
            }
            do { try await task.send(.string(json)) } catch {if self.socket===task {self.closeSocket();self.message="Controls disconnected."}}
        }
    }
    var awaitingResume: Bool { lifecycle.handoff.waiting && status?.phone_visible == true }
    var canWake: Bool {
        guard foreground, connected, socketReady, let s = status, s.game_hooked == true, phoneCall == nil,
              ProcessInfo.processInfo.systemUptime - lastStatus < 2 else { return false }
        return !lifecycle.handoff.waiting || lifecycle.handoff.canResume(s)
    }
    func wake(){
        guard canWake, let s = status else { return }
        lifecycle.handoff = CallHandoff()
        if s.phone_visible == true { applyStatus(s,call:nil,fromSocket:false) } else { call("/api/unlock",[:]) }
    }
    func stow(){ guard phoneCall==nil else{return};cancelContact();call("/api/lock",[:]);stopVideo() }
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
        guard ready,let s=status,!(s.back_only == true && btn != "B") else{return}
        // MVP: common navigation only, no unscoped gamepad commands.
        guard ["UP","DOWN","LEFT","RIGHT","A","B"].contains(btn) else{return}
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
    private func cancelContact() {
        cameraDrag = nil
        if gestureRoute != nil { gestureBlocked = true }
        if let old = contact {
            contact = nil
            call("/api/touch", ["x": String(old.x), "y": String(old.y), "down": "0", "cancel": "1"], route: old.route)
        }
    }
}

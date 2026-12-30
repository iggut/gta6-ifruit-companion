-- Replay the installed launcher with the real SDK. All provider, microphone
-- and handset operations end at this in-memory event log.
local function exercise(noRemote, interrupt)
    local w = {
        handlers={}, events={}, draw={}, receipts={}, sounds={}, valid=true, open=true,
        screen=5, asked=true, t=1, count=0, challenge=10, seq=0,
    }
    local nop=function() end
    local function yes() return true end
    local phone = {
        app_add=function() return 7 end, app_remove=nop,
        app_poll=function() if w.asked then w.asked=false return 1 end return 0 end,
        is_open=function() return w.open end
    }
    local width = 690 * 1080 / 1206
    local Draw = {
        begin_frame=nop, end_frame=nop, set_screen=nop, rect=nop, round_rect=nop, image=nop, native_call=nop,
        backend=function() return "game" end, width=function() return width end, height=function() return 1080 end,
        count=function() return 0 end, measure=function(text) return #text * 10 end,
        shape=nop, set_alpha=nop,
        text=function(text,x,y,style) w.draw[text] = {x=x,y=y,style=style} end,
    }
    local function call(name,_,a,b,c)
        if name=="PLAYER::PLAYER_PED_ID" then return "ped" end
        if name=="ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" and w.valid then return "phone" end
        if name=="MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED" or name=="ENTITY::GET_ENTITY_MODEL" then return 77 end
        if name=="0x720E1FEEB8C2F549" then return w.paused and 1 or 0 end
        if name=="0x05DB53CE80F94EE6" then return w.seen or w.screen end
        if name=="0x92C93F43E72CA7D7" then return 1 end
        if name=="0x1C97BB4B57671734" then return 9 end
        if name=="0x8322B5196D98C143" then w.screen=c return true end
        if name=="PAD::IS_CONTROL_PRESSED" then return false end
    end
    local vise = {
        log=nop, joaat=function() return 1 end,
        time={clock=function() return w.t end},
        input={is_key_down=function(vk) return w.key==vk end,is_down=function(k) return w.key==k end,
            pad_is_down=function(button) return w.pad==button or w.modifier==button end,pad_connected=function() return false end,
            just_pressed=function(k) return false end},
        native={available=yes,call=call,handle_valid=function(e) return e~=nil and (e~="phone" or w.valid) end},
        gameui={available=yes,phone=phone,picture_load=function() return "icon" end},
        events={
           on=function(name,fn) w.handlers[name]=fn end,
           emit=function(name,p)
              if name=="ifruit:page_v1" then
                  if p.navigation then
                      assert(w.page.open and w.page.local_only and w.page.revision==p.revision
                          and p.challenge==w.challenge and p.target==9 and p.app=="fruitbridge")
                      table.insert(w.sounds,p.navigation)
                  elseif p.action_seq then table.insert(w.receipts,p.action_seq) else w.page=p end
                  return
              end
              if name=="fruitbridge.screen.open" then table.insert(w.events,"open "..p.provider)
              elseif name=="fruitbridge.microphone.pick" then table.insert(w.events,"pick "..p.s)
              elseif name=="fruitbridge.screen.close" then table.insert(w.events,"close")
              elseif name=="fruitbridge.microphones" then table.insert(w.events,"list")
              elseif name=="fruitbridge.tile" or name=="fruitbridge.body" then return
              elseif name=="fruitbridge.answer" then table.insert(w.events,"answer "..p.s)
              elseif name=="fruitbridge.paused" or name=="fruitbridge.handset" then return
              else error("unexpected external action "..name) end
           end
        },
        on_tick=function(fn) w.tick=fn end,on_unload=function(fn) w.unload=fn end
    }
    local function sdk()
-- INSERT SDK
    end
    local function require(name)
        if name=="ui_kit_draw" then return Draw end
        if name=="ifruit_phone" and not noRemote then return sdk() end
        error("unavailable "..name)
    end
    local function install()
-- INSERT SCRIPT
    end
    install()
    local wireless = w.handlers["fruitbridge.paired"] ~= nil
    local function run(n)
        for i=1,n or 1 do
            w.t+=.02
            if not noRemote and w.count%4==0 then
                w.handlers["ifruit:handset_v1"]({kind="probe",target=9,challenge=w.challenge})
            end
            w.count+=1
            w.draw={}
            w.tick(.02)
        end
    end
    local function expect(want)
        local got=table.concat(w.events,",")
        assert(got==want,"expected "..want..", got "..got)
        w.events={}
    end
    local function mics(names)
        w.handlers["fruitbridge.microphones.list"]({s=names or "Mic1\nMic2\nMic3\nMic4\nMic5\nMic6\nMic7\nMic8\nMic9",picked=1})
    end
    local function send(kind,y,page,x,hold)
        w.seq+=1
        local p=page or w.page
        assert(p and p.open,"no owner at "..w.t)
        w.handlers["ifruit:handset_v1"]({
            kind=kind,x=x or .5,y=(y or 0)/1080,app=p.app,challenge=p.challenge,
            seq=w.seq,revision=p.revision,target=p.target,held_ms=hold,
        })
    end
    local function tap(y,x)
        send("tap",y,nil,x)
        run(3)
    end
    local function key(k)
        send(k)
        run(3)
    end
    local function shown(text) assert(w.draw[text],"not shown: "..text.." @"..w.t) end
    local checked = 0
    local function feedback(expected)
        if expected then
            checked+=1
            assert(w.receipts[checked]==w.seq,"missing confirmation for "..w.seq)
        end
        assert(#w.receipts==checked,"unexpected confirmation at "..w.seq)
    end
    run(2)
    expect("list")
    mics()
    run(10)
    assert(w.screen==9)
    shown("Physical Android")
    if noRemote then
        w.key="DOWN" run()
        w.key=nil run()
        w.key="ENTER" run()
        expect("open virtual")
        w.key=0x08 run()
        expect("close")
        feedback(false)
        return
    end
    assert(w.page.open and w.page.app=="fruitbridge" and w.page.action_receipts, "missing launcher receipts")
    if interrupt=="pairing" or interrupt=="ring" or interrupt=="chord" then
        if not wireless then return end
        shown("USB or Wi-Fi")
        tap(230)
        feedback(true)
        shown("Connect physical Android?")
        run(35)
        tap(230)
        feedback(false)
        expect("")
        w.key="ENTER" run()
        w.key=nil run(8)
        expect("open physical")
        if interrupt=="pairing" then
            local before=w.page
            send("back")
            w.key="ENTER" run()
            w.key=nil run(6)
            shown("Pair over Wi-Fi")
            assert(not w.page.open,"provider controls still active while pairing")
            send("accept",nil,before)
            send("back",nil,before)
            run(5)
            shown("Pair over Wi-Fi")
            expect("")
            feedback(false)
            w.key="TAB" run()
            w.key=nil run(10)
            assert(not w.draw["Pair over Wi-Fi"] and w.page.open)
            key("back") feedback(true)
            expect("close")
            shown("FruitBridge")
            return
        end
        key("back") feedback(true)
        expect("close")
        run(7)
        w.handlers["fruitbridge.keys"]({s="buttons=script\nanswer=PAGEUP\ndecline=PAGEDOWN\nanswer#=33:0:0\ndecline#=34:0:0"})
        -- The fixture only draws the mod's synthetic call, without a receiver.
        w.handlers["fruitbridge.ring"]({s="70416e6e610a48656c6c6f"})
        run(10)
        shown("ANSWER") shown("DECLINE")
        tap(340) feedback(true)
        run(35)
        send("tap",340)
        if interrupt=="chord" then
            w.modifier,w.pad="LB","DPAD_RIGHT"
            run()
            w.modifier,w.pad=nil,nil
            run(4)
            expect("answer accept")
        else
            w.handlers["fruitbridge.key"]({s="decline"})
            run(5)
            expect("answer decline")
        end
        shown("FruitBridge")
        feedback(false)
        return
    end
    if interrupt=="lost" then
        w.seen=27
        w.key="DOWN"
        run()
        assert(#w.sounds==0 and not w.page.open,"lost attachment")
        feedback(false)
        return
    end
    if interrupt=="physical" then
        local function press(k,pad)
            w.key,w.pad=k,pad
            run(3)
            w.key,w.pad=nil,nil
            run(5)
        end
        press("UP") -- already at the top
        assert(#w.sounds==0)
        send("tap",340)
        press("DOWN")
        assert(table.concat(w.sounds,",")=="move","keyboard move wins over remote tap")
        feedback(false)
        press(nil,"DPAD_DOWN")
        press("DOWN") -- bottom of the list
        press(nil,"A")
        expect("list")
        shown("Microphone")
        press("DOWN")
        press(nil,"Y")
        shown("FruitBridge")
        assert(table.concat(w.sounds,",")=="move,move,select,move,back","picker navigation")
        table.clear(w.sounds)
        press("ENTER")
        press(nil,"DPAD_DOWN")
        press("ENTER")
        expect("list,pick 2")
        shown("FruitBridge")
        assert(table.concat(w.sounds,",")=="select,move,select","choose a microphone")
        press(0x08)
        assert(not w.page.open and w.screen==5)
        assert(table.concat(w.sounds,",")=="select,move,select,back")
        expect("")
        feedback(false)
        return
    end
    if interrupt then
        local mic = interrupt=="mic"
        if mic then
            tap(430) feedback(true)
            expect("list")
            run(8)
        end
        local y = if mic then 276 else 340
        tap(y) feedback(true)
        run(35)
        send("tap",y)
        if mic then w.handlers["fruitbridge.live"]({mic=1})
        elseif interrupt=="key" then w.handlers["fruitbridge.key"]({s="rotate"})
        elseif interrupt=="hand" then w.valid=false
        elseif interrupt=="target" then w.seen=77
        elseif interrupt=="stall" then w.t+=.46
        elseif interrupt=="unload" then w.unload("shutdown") end
        if interrupt~="unload" then run() end
        assert(not w.page.open,interrupt.." should invalidate a prompt")
        feedback(false)
        expect("")
        return
    end
    w.seen=5 -- previous display during attachment
    tap(300) -- gap
    tap(330,.03) -- outside
    send("tap",330,nil,.5,900) run(2)
    key("up") -- clamped
    feedback(false)
    key("down") feedback(true)
    assert(w.draw["Virtual Android"].style.face=="bold")
    key("up") feedback(true)
    key("accept") feedback(true)
    shown(if wireless then "Connect physical Android?" else "Connect USB Android?")
    shown("Press Enter in game. Back cancels.")
    run(35)
    tap(230) feedback(false)
    expect("") -- no remote physical connection
    key("back") feedback(true) run(6)
    shown("FruitBridge")
    tap(330) feedback(true)
    shown("Start Virtual Android?")
    tap(330) feedback(false) -- too early
    run(33)
    key("accept") feedback(false) -- repeated Select cannot confirm
    expect("")
    key("back") feedback(true) run(6)
    tap(430) feedback(true)
    expect("list")
    mics()
    run(10)
    shown("Mic7")
    tap(250+6*92+40) feedback(true)
    shown("Use microphone 7?")
    assert(w.draw.Mic7.y==250+6*92+12)
    run(33)
    tap(250+6*92+40) feedback(true)
    expect("pick 7")
    run(6)
    tap(430) feedback(true)
    expect("list")
    run(6)
    tap(300) feedback(true)
    run(33)
    send("tap",300)
    mics("New1\nNew2")
    run(6)
    shown("New1")
    expect("")
    feedback(false) -- replaced microphone list invalidates queued input
    key("back") feedback(true) run(6)
    shown("FruitBridge")
    tap(340) feedback(true)
    run(32)
    w.key="UP"
    send("tap",340)
    run()
    w.key=nil
    run(8)
    expect("")
    feedback(false)
    assert(w.draw["Physical Android"].style.face=="bold")
    tap(340) feedback(true)
    run(32)
    w.challenge+=1
    run(6)
    tap(340) feedback(false)
    expect("")
    run(8)
    tap(340) feedback(true)
    shown("Start Virtual Android?")
    run(210)
    shown("FruitBridge")
    expect("")
    feedback(false) -- prompt expired
    local old=w.page
    tap(340) feedback(true)
    run(32)
    send("tap",340,old)
    run()
    expect("")
    feedback(false) -- stale revision
    tap(340) feedback(true)
    expect("open virtual")
    run(8)
    tap(340)
    for _,button in {"accept","down","up","tab_right"} do key(button) end
    expect("")
    feedback(false) -- the external display has no remote controls
    local count=#w.sounds
    w.key="DOWN" run(2)
    w.key=nil run(6)
    assert(#w.sounds==count,"provider input leaked a launcher sound")
    key("back") feedback(true)
    expect("close")
    run(8)
    shown("FruitBridge")
    tap(430) feedback(true)
    expect("list")
    run(7)
    tap(290) feedback(true)
    shown("Press Enter in game. Back cancels.")
    run(35)
    tap(290) feedback(false)
    expect("") -- no virtual device microphone power cycle
    key("back") feedback(true) run(8)
    shown("New1")
    key("back") feedback(true) run(8)
    shown("FruitBridge")
    key("back") feedback(true)
    assert(w.page.open==false and w.screen==5)
    expect("")
    w.unload("reload")
end
exercise(true)
exercise(false,"physical")
exercise(false,"lost")
exercise(false)
for _,reason in {"mic","key","hand","target","stall","unload","pairing","ring","chord"} do exercise(false,reason) end
print("FruitBridge launcher, confirmations, physical device protection, microphone changes and provider isolation passed")

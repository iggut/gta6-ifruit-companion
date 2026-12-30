-- Installed-source test. Render the adapted menu with an in-memory account.
-- The actual phone module receives probes and gestures through its listener.
local function exercise(scenario)
    local listeners, text, held = {}, {}, {}
    local typing = 0
    local tick, ack, pressed, physicalAction
    local confirmed, moved, cues = {}, {}, {}
    local balance, transfers, target = 150000, 0, 35
    local db = { rt_garage_17 = "empty:empty:0:0" }
    local function yes() return true end
    local function noop() end
    local function call(name, _signature, _entity, value, id)
        if name == "0xE224B6D0A7FBE8EF" then return value == physicalAction end
        if name == "0x6471F11FF69D8A77" or name == "PLAYER::PLAYER_PED_ID" then return "player" end
        if name == "0xC9C4698B309482AE" or name == "0x6DEF2C9A2589560C" then return 44 end
        if name == "0x562E4C2A72A20A2F" then return "phone" end
        if name == "0x1C97BB4B57671734" then return 321 end
        if name == "0x8322B5196D98C143" then target = id return id end
        if name == "0x05DB53CE80F94EE6" then return if scenario == "underlay" then 35 else target end
        if name == "0x92C93F43E72CA7D7" then return 10 end
        if name == "INVENTORY::_INVENTORY_GET_INVENTORY_ID_FROM_PED" then return 17 end
        if name == "STREAMING::IS_MODEL_VALID" then return true end
        if name == "VISE::_ADD_CASH" then
            if value ~= 0 then
                balance += value
                transfers += 1
            end
            return balance
        end
    end
    local function just(k)
        assert(not sharedKeys or k ~= 0xDB, "ViceHustling would suppress game controls")
        return k == pressed
    end
    local function down(k) return just(k) or held[k] == true end
    local launch = true
    local vise = {
        native = { call=call, available=yes, handle_valid=yes },
        input = { just_pressed=just, pad_just_pressed=just, is_key_down=down, pad_is_down=down },
        events = {
            on=function(k,f) listeners[k] = f end,
            emit=function(k,v)
                if k == "ifruit:palmshift_search_v1" then
                    assert(v == "active", "the editor never sends key codes or text")
                    typing += 1
                    return
                end
                if k ~= "ifruit:page_v1" then return end
                if v.navigation then
                    assert(ack.open and ack.local_only and not ack.back_only and ack.action_receipts)
                    assert(v.app == ack.app and v.target == ack.target and v.challenge == ack.challenge)
                    assert(v.revision == ack.revision and not v.action_seq and not v.scroll_seq)
                    assert(target == 321 and v.local_seq > #cues)
                    table.insert(cues,v.navigation)
                elseif v.action_seq then table.insert(confirmed,v.action_seq)
                elseif v.scroll_seq then table.insert(moved,v.scroll_seq)
                else ack = v end
            end,
        },
        gameui = { phone = {
            app_add=function() return 100 end,
            app_poll=function() if launch then launch = false return 100 end return 0 end,
            is_open=yes,
        }},
        storage = {
            get=function(k) return db[k] end,
            set=function(k,v) db[k] = v return true end,
        },
        log=function(s) if string.find(s, "error:", 1, true) then error(s) end end,
        on_tick=function(f) tick = f end,
        on_unload=noop,
        mm3_64=function() return 888 end,
    }
    local width = 690 * 1080 / 1206
    -- UI-kit advances for the five prefixes of the keyboard legend.
    local advances = {
        ["X  +"] = 46, ["X  +     "] = 84,
        ["X  +     B  Delete"] = 193, ["X  +     B  Delete     "] = 227,
        ["X  +     B  Delete     A  OK"] = 296,
        ["X  +     B  Cancella"] = 219, ["X  +     B  Cancella     "] = 253,
        ["X  +     B  Cancella     A  OK"] = 322,
    }
    local function measure(prefix,size,bold)
        assert(size == 26 and bold == true)
        return advances[prefix]
    end
    local draw = {
        width=function() return width end, height=function() return 1080 end,
        begin_frame=function() table.clear(text) end,
        text=function(s,x,y) text[x..":"..y] = s end,
        backend=function() return "game" end, picture=yes, image=noop,
        set_screen=noop, end_frame=noop, rect=noop, round_rect=noop, measure=measure,
    }
    local function sdk()
-- INSERT SDK
    end
    local function require(name)
        if name == "ifruit_phone" and scenario == "legacy" then
            local module = sdk()
            local bind = module.bind
            module.bind = function(...)
                local phone = bind(...)
                phone.physical = nil
                return phone
            end
            return module
        end
        if name == "ifruit_phone" and scenario ~= "missing" then return sdk() end
        if name == "ui_kit_draw" then return draw end
        error("unavailable in replay: "..name)
    end
    local function app()
-- INSERT SCRIPT
    end
    app()
    local function frame(n, dt)
        for _ = 1, n or 1 do tick(dt or 0.025) pressed = nil end
    end
    local function key(k) pressed = k frame() end
    local function expect(x,y,want)
        local got = text[x..":"..y]
        assert(got == want, "expected "..want..", got "..tostring(got))
    end
    local function title(want) expect(28,70,want) end
    frame(4)
    title("Catalog")
    if scenario == "missing" then
        frame(12)
        key("DPAD_RIGHT") key("A")
        title("Details") expect(45,443,"Cavalcade XL")
        key("B") title("Catalog")
        key(13) title("Details")
        key(27) title("Catalog")
        key("B")
        assert(not ack and target == 35 and transfers == 0)
        return
    end
    local listen = listeners["ifruit:handset_v1"]
    local seq, challenge = 0, 0
    local function probe()
        challenge += 1
        listen({kind="probe", target=321, challenge=challenge})
        frame()
    end
    local function sync()
        frame(2)
        probe()
        assert(ack and ack.open and ack.challenge == challenge and ack.app == "palmshift_rt")
    end
    local function queue(kind,x,y,owner,rows)
        local page = owner or ack
        seq += 1
        listen({app=page.app, target=page.target, revision=page.revision, challenge=page.challenge,
            seq=seq, kind=kind, x=x and x/width, y=y and y/1080, rows=rows})
    end
    local function send(k,x,y) sync() queue(k,x,y) frame() end
    local function tap(x,y) send("tap",x,y) end
    local function filterY(i) return if scaled then 155+83*(i-1) else 156+92*(i-1) end
    probe()
    assert(not ack)
    frame(10)
    assert(target == 321)
    if scenario == "legacy" then
        sync() queue("back") key(13) title("Details")
        assert(not ack.open and #cues == 0)
        send("back") title("Catalog")
        assert(#confirmed == 1)
        return
    end
    if scenario == "keys" then
        sync()
        local old = ack
        queue("accept") key("DPAD_RIGHT")
        assert(ack.local_only and table.concat(cues) == "move", "missing physical click")
        queue("accept")
        frame(2)
        assert(ack.open and not ack.local_only)
        queue("back",nil,nil,old) frame()
        title("Catalog")
        key(13) title("Details") expect(45,443,"Cavalcade XL")
        -- The replay has no registration provider. An error in the footer
        -- must not acknowledge a purchase or sound a second Select.
        key(13) title("Details")
        assert(#cues == 2 and transfers == 0)
        key("B") title("Catalog")
        key(38) key(38) -- second Up is clamped at the header
        key("A") title("Filters")
        assert(table.concat(cues,",") == "move,select,back,move,select", table.concat(cues,","))
        assert(#confirmed == 0 and #moved == 0)
        tap(180,filterY(6))
        sync() queue("accept") key(65) expect(33,177,"A")
        key(8) expect(33,177,"Name, make or model ID")
        assert(#cues == 5, "typing or deleting text clicked")
        key(39) key(27) title("Filters")
        key(8) title("Catalog")
        assert(#cues == 8 and cues[6] == "move" and cues[7] == "back" and cues[8] == "back")
        key("B")
        assert(target == 35 and not ack.open and #cues == 9 and cues[9] == "back")
        assert(#confirmed == 1 and transfers == 0)
        return
    end
    if scenario == "restore" then
        tap(82,222) tap(105,1045) tap(197,611)
        title("Purchase")
        sync()
        queue("tap",170,738)
        target = 35
        key(38)
        assert(#cues == 0 and transfers == 0 and not ack.open and target == 35)
        return
    end
    if scenario == "last" then
        -- Start in the sixth slot. The final page has only two cars.
        tap(470,702) send("back")
        for _=1,27 do send("tab_right") end
        title("Catalog") expect(40,363,"Avarus") expect(327,363,"Zombie Bobber")
        send("adjust_left",311,500) expect(40,363,"Avarus")
        send("accept") title("Details") expect(45,443,"Zombie Bobber")
        assert(transfers==0)
        return
    end
    tap(308,251) tap(115,430) title("Catalog") -- gaps
    assert(#confirmed == 0 and #moved == 0, "gap sounded")
    sync()
    assert(ack.action_receipts, "menu must confirm hits")
    assert(ack.swipe_pages and ack.swipe_values and ack.swipe_rows, "missing catalog gestures")
    local first = ack
    queue("adjust_left",440,360)
    local pageTurn = seq
    queue("tap",440,360)
    frame(4)
    title("Catalog") expect(40,363,"Comet S2")
    sync()
    assert(first.revision ~= ack.revision)
    assert(#confirmed == 1 and confirmed[1] == pageTurn, "one click for the accepted page")
    queue("tab_right",nil,nil,first)
    frame()
    expect(40,363,"Comet S2")
    send("tab_left") expect(40,363,"Banshee")
    send("tab_left") expect(40,363,"Banshee")
    assert(#confirmed == 2 and confirmed[2] == seq-1, "stale or clamped page clicked")
    send("tab_right") expect(40,363,"Comet S2")
    send("adjust_right",202,350) expect(40,363,"Banshee")
    send("adjust_right",100,161) expect(45,148,"<  Sports  >")
    send("adjust_left",100,161) expect(45,148,"<  All  >")
    tap(500,166) title("Filters")
    sync()
    assert(not ack.swipe_pages and ack.swipe_values)
    send("adjust_right",350,169) expect(569,filterY(1),"Sports")
    send("adjust_left",335,601) title("Filters") expect(569,filterY(1),"Sports")
    send("adjust_left",335,721) expect(569,filterY(1),"Sports")
    send("adjust_left",335,166) expect(569,filterY(1),"All")
    if scaled then
        expect(569,filterY(10),"100%")
        tap(289,filterY(10)-26) -- gap above the price setting
        assert(not db.rt_price_percent)
        local before = #confirmed
        send("adjust_right",289,filterY(10))
        expect(569,filterY(10),"110%")
        sync()
        local quote = ack
        queue("adjust_right",289,filterY(10)) frame(2)
        expect(569,filterY(10),"120%")
        assert(ack.challenge == quote.challenge and ack.revision ~= quote.revision, "same-row price change kept an old route")
        queue("tap",289,filterY(10),quote) frame()
        assert(db.rt_price_percent == 120 and #confirmed == before+2)
        send("adjust_left",289,filterY(10))
        send("adjust_left",289,filterY(10))
        assert(db.rt_price_percent == 100 and transfers == 0)
        -- An already held PlayStation face button and an action edge
        -- sampled before masking must take priority over a queued tap.
        sync() queue("tap",289,filterY(10))
        held.CROSS = true
        frame()
        assert(ack.local_only and db.rt_price_percent == 110 and cues[1] == "select")
        probe()
        assert(ack.local_only and #cues == 1, "held alias repeated or let the phone take over")
        held.CROSS = nil
        frame()
        sync() queue("tap",289,filterY(10))
        physicalAction = 0x911CB09E
        frame()
        physicalAction = nil
        assert(ack.local_only and cues[2] == "move" and #confirmed == before+4 and db.rt_price_percent == 110)
        send("adjust_left",289,filterY(10))
        sync() queue("scroll",nil,nil,nil,-1) frame()
        sync() queue("scroll",nil,nil,nil,1) frame()
        send("accept")
        assert(db.rt_price_percent == 110, "scroll could not reach Prices")
        send("adjust_left",289,filterY(10))
        assert(#moved == 2)
    end
    send("back") title("Catalog")
    tap(470,702) title("Details") expect(45,443,"Gauntlet Hellfire")
    tap(169,770) title("Catalog")
    tap(35,215) title("Details") expect(45,443,"Banshee")
    send("back")
    -- A row move invalidates Select even within the same six-card page.
    sync()
    queue("scroll",nil,nil,nil,1)
    local scrollSeq, priorMoves = seq, #moved
    queue("accept")
    frame(4) title("Catalog")
    assert(#moved==priorMoves+1 and moved[#moved]==scrollSeq, "expected a single scroll confirmation")
    sync()
    queue("scroll",nil,nil,nil,2)
    frame(6)
    title("Catalog") expect(40,363,"Comet S2")
    tap(169,251) title("Details") expect(45,443,"Comet S2")
    tap(177,687) assert(db.rt_stars == "comet7")
    tap(177,687) assert(db.rt_stars == "")
    tap(177,687)
    send("back")
    tap(500,166) title("Filters")
    tap(133,filterY(4)) expect(569,filterY(4),"Yes")
    tap(101,filterY(8)) title("Catalog") expect(40,363,"Comet S2")
    assert(not text["327:363"])
    sync()
    assert(not ack.swipe_pages)
    send("adjust_left",430,310) title("Catalog") expect(40,363,"Comet S2")
    tap(500,166) tap(350,filterY(7)) expect(569,filterY(4),"No")
    assert(typing == 0, "catalog browsing blocked the game keyboard")
    tap(180,filterY(6)) title("Search")
    local beforeTyping = typing
    frame(3)
    assert(typing == beforeTyping + 3, "Search did not renew keyboard protection")
    if scenario == "replaced" then
        target = 987
        frame(2)
        assert(typing == beforeTyping + 3, "another display inherited the keyboard")
        return
    end
    expect(38,788,"X  +     B  Delete     A  OK")
    tap(193,321) tap(463,397) tap(322,393)
    sync()
    local box = ack.catalog_search
    assert(box and box.left < 500 and box.right > 500 and box.top < 165 and box.bottom > 165)
    local function search(v, page)
        seq += 1
        listen({app=page.app, target=page.target, revision=page.revision, challenge=page.challenge,
            seq=seq, kind="catalog_search", query=v})
    end
    local old, prior = ack, #confirmed
    for _,bad in {true, 42, "BAD!", "NEW\nLINE", string.rep("X",21)} do
        search(bad,ack) frame() expect(33,177,"COM")
    end
    assert(#confirmed == prior)
    search("S2 - 1",ack) frame() expect(33,177,"S2 - 1")
    assert(confirmed[#confirmed] == seq)
    frame(2)
    search("STALE",old) frame() expect(33,177,"S2 - 1")
    sync()
    search("IGNORED",ack) key(65) expect(33,177,"S2 - 1A")
    sync()
    search("",ack) frame()
    sync()
    search("COM",ack) frame() expect(33,177,"COM")
    key(if sharedKeys then "X" else 0xDB) expect(33,177,"COMM")
    send("back") expect(33,177,"COM")
    tap(64,801) expect(33,177,"COMM")
    tap(177,801) expect(33,177,"COM")
    tap(103,801) tap(248,801) tap(452,801) expect(33,177,"COM") -- gaps and blank space
    draw.measure = nil
    tap(177,801) tap(314,805) expect(33,177,"COM")
    draw.measure = measure
    advances["X  +     B  Delete     A  OK"] = 552
    tap(177,801) tap(314,805) expect(33,177,"COM") -- ellipsized
    advances["X  +     B  Delete     A  OK"] = 296
    tap(334,672) tap(405,665) expect(33,177,"COM -")
    tap(177,810) send("back") expect(33,177,"COM")
    sync() queue("tap",193,321) key(69) expect(33,177,"COME")
    -- Fold7 replay at (260,763) in a 512 by 1024 frame landed on OK.
    tap(width * 260/512,1080 * 763/1024) title("Filters") expect(569,filterY(6),"COME")
    local stopped = typing
    frame(2)
    assert(typing == stopped, "keyboard stayed blocked after leaving Search")
    -- Change language without reopening the app. The old OK position now
    -- falls in a gap, and the translated legend ends farther to the right.
    tap(153,filterY(9)) tap(180,filterY(6))
    expect(38,788,"X  +     B  Cancella     A  OK")
    tap(274,805) expect(33,177,"COME")
    tap(348,805) expect(569,filterY(6),"COME")
    tap(153,filterY(9)) title("Filters")
    tap(123,filterY(8)) title("Catalog") expect(40,363,"Comet S2")
    tap(533,156) tap(178,filterY(7)) tap(121,filterY(8))
    tap(125,154) expect(45,148,"<  Sports  >")
    tap(50,150) expect(45,148,"<  All  >")
    tap(251,154) expect(45,148,"<  Sports  >")
    tap(50,150) expect(45,148,"<  All  >")
    tap(350,300) expect(45,443,"Cavalcade XL")
    tap(172,1046) title("Choose a slot")
    tap(100,600) title("Purchase")
    send("back") title("Choose a slot")
    tap(100,300) title("Purchase")
    sync()
    local old = ack
    queue("tap",150,724)
    balance = 142000
    frame(1,1)
    title("Catalog")
    sync() queue("tap",150,724,old) frame()
    title("Catalog")
    tap(412,319) tap(148,1049) tap(150,638) title("Purchase")
    sync() queue("tap",148,726) key("B") title("Choose a slot")
    tap(51,333) title("Purchase")
    sync() queue("tap",163,724)
    held.DPAD_UP = true
    frame()
    held.DPAD_UP = nil
    tap(56,808) title("Details")
    tap(120,1037) tap(400,622) title("Purchase")
    assert(transfers == 0)
    sync() queue("tap",140,734) queue("tap",140,734) frame(3)
    title("Purchased")
    assert(transfers == 1 and balance == 103000 and db.rt_garage_17 == "empty:cavalcade3:0:39000")
    tap(129,812) title("Catalog")
    tap(110,930) title("Garage")
    tap(377,172) expect(47,794,"Marina   Cavalcade XL")
    tap(84,674) title("Details")
    tap(55,1041) assert(db.rt_stars == "cavalcade3,comet7")
    tap(118,688) title("Sale")
    send("back") title("Details")
    send("back") title("Garage")
    send("back") title("Catalog")
    sync() queue("tap",140,270) key(13)
    title("Details") expect(45,443,"Cavalcade XL")
    send("back") send("back")
    assert(not ack.open and target == 35 and transfers == 1)
    assert(confirmed[#confirmed]==seq, "Back was not confirmed before close")
end
for _, scenario in {"missing", "keys", "legacy", "restore", "attached", "underlay", "replaced", "last"} do exercise(scenario) end
print("Palmshift grid, search, payment gates, input priority, physical cues, handoff and fallback passed")

-- Installed-source test. Render the adapted menu with an in-memory account.
-- The actual phone module receives probes and gestures through its listener.
local function exercise(scenario)
    local listeners, text, held = {}, {}, {}
    local tick, ack, pressed
    local balance, transfers, target = 150000, 0, 35
    local db = { rt_garage_17 = "empty:empty:0:0" }
    local function yes() return true end
    local function noop() end
    local function call(name, _signature, _entity, value, id)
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
            emit=function(k,v) if k == "ifruit:page_v1" then ack = v end end,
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
    probe()
    assert(not ack)
    frame(10)
    assert(target == 321)
    if scenario == "restore" then
        tap(82,222) tap(105,1045) tap(197,611)
        title("Purchase")
        sync()
        queue("tap",170,738)
        target = 35
        frame()
        assert(transfers == 0 and not ack.open and target == 35)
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
    sync()
    assert(ack.swipe_pages and ack.swipe_values and ack.swipe_rows, "missing catalog gestures")
    local first = ack
    queue("adjust_left",440,360)
    queue("tap",440,360)
    frame(4)
    title("Catalog") expect(40,363,"Comet S2")
    sync()
    assert(first.revision ~= ack.revision)
    queue("tab_right",nil,nil,first)
    frame()
    expect(40,363,"Comet S2")
    send("tab_left") expect(40,363,"Banshee")
    send("tab_left") expect(40,363,"Banshee")
    send("tab_right") expect(40,363,"Comet S2")
    send("adjust_right",202,350) expect(40,363,"Banshee")
    send("adjust_right",100,161) expect(45,148,"<  Sports  >")
    send("adjust_left",100,161) expect(45,148,"<  All  >")
    tap(500,166) title("Filters")
    sync()
    assert(not ack.swipe_pages and ack.swipe_values)
    send("adjust_right",350,169) expect(569,156,"Sports")
    send("adjust_left",335,601) title("Filters") expect(569,156,"Sports")
    send("adjust_left",335,721) expect(569,156,"Sports")
    send("adjust_left",335,166) expect(569,156,"All")
    send("back") title("Catalog")
    tap(470,702) title("Details") expect(45,443,"Gauntlet Hellfire")
    tap(169,770) title("Catalog")
    tap(35,215) title("Details") expect(45,443,"Banshee")
    send("back")
    -- A row move invalidates Select even within the same six-card page.
    sync()
    queue("scroll",nil,nil,nil,1)
    queue("accept")
    frame(4) title("Catalog")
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
    tap(133,435) expect(569,432,"Yes")
    tap(101,802) title("Catalog") expect(40,363,"Comet S2")
    assert(not text["327:363"])
    sync()
    assert(not ack.swipe_pages)
    send("adjust_left",430,310) title("Catalog") expect(40,363,"Comet S2")
    tap(500,166) tap(350,701) expect(569,432,"No")
    tap(180,650) title("Search")
    expect(38,788,"X  +     B  Delete     A  OK")
    tap(193,321) tap(463,397) tap(322,393)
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
    tap(width * 260/512,1080 * 763/1024) title("Filters") expect(569,616,"COME")
    -- Change language without reopening the app. The old OK position now
    -- falls in a gap, and the translated legend ends farther to the right.
    tap(153,908) tap(180,650)
    expect(38,788,"X  +     B  Cancella     A  OK")
    tap(274,805) expect(33,177,"COME")
    tap(348,805) expect(569,616,"COME")
    tap(153,908) title("Filters")
    tap(123,818) title("Catalog") expect(40,363,"Comet S2")
    tap(533,156) tap(178,727) tap(121,812)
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
end
for _, scenario in {"missing", "restore", "attached", "underlay", "last"} do exercise(scenario) end
print("Palmshift grid, search, payment gates, input priority, handoff and fallback passed")

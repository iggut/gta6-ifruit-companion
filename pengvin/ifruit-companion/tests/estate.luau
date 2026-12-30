-- Replay the pinned script's actual selectors, row closures and update.
local now, probe, frame, receipts, physical, held, shown = 1, nil, nil, 0, nil, nil, 9
local vise = {
    time={clock=function() return now end},
    events = {
        on = function(name, cb) assert(name=="ifruit:handset_v1") probe=cb end,
        emit = function(name, data)
            if name ~= "ifruit:page_v1" then return end
            if data.action_seq or data.scroll_seq then receipts+=1
            elseif data.open ~= nil then frame=if data.open then data else nil end
        end,
    },
}
local function sdk()
-- INSERT SDK
end
local function require(key) assert(key=="ifruit_phone") return sdk() end
local Input = {pressed=function(k) return k==physical end, held=function(k) return k==held end}
local P = {W=690,H=1206,width=function(s) return #s*10 end}
local Glass = {attached=true, entity="phone", id=9, original=5, confirmed=true,
    handset=function() return "phone" end, screen_of=function() return shown end}
local App = {screen="glass",is_open=true,splash=0,filter=1}
local toast = {till=0}
local TABS, FILTERS = {1,2,3,4}, {{"All",function() return true end},{"House",function(p) return p.id=="C" end}}
local A,B,C = {id="A",price=100},{id="B",price=110},{id="C",price=120}
local PROPERTIES, favorites, owned, current, confirm = {A,B,C}, {}, {}, nil, nil
local function mine(id) return owned[id] end
local squatters, tenants = {}, {}
local Mapa = {routed=function() return nil end}
local Fabula = {why_not=function() return nil end}
local Remont = {rent=function() return 10 end, next=function() return nil end, busy=function() return false end}
local Scena = {blocked=function() return nil end, Glos={}}
local function waiting_rent() return 500 end
local function T(s) return s end
local function money(n) return tostring(n) end
local function forbidden() error("unexpected game operation") end
local ask_buy, visit_and_close, collect_all = forbidden, forbidden, forbidden
-- INSERT LIST
-- INSERT MENU

local Draw = {state={skipped=false}}
P.count, P.peak, P.begin = 0, 0, function() end
Glass.draws = 0
Glass.render = function() Glass.draws+=1 end
Glass.side = function() end
-- INSERT DRAW
local function step(n)
    for i=1,n or 1 do
        now+=0.02
        probe({target=9,challenge=12,kind="probe"})
        if not App:update(0.02) then handset.close() return false end
        App:draw()
    end
    return true
end
local seq=0
local function send(kind,x,y,rows)
    seq+=1
    assert(frame and frame.open and frame.app=="grand-land-lord")
    probe({kind=kind,app=frame.app,challenge=12,revision=frame.revision,target=9,seq=seq,
        x=x and x/P.W,y=y and y/P.H,rows=rows})
end
local function tap(x,y,delta)
    local n=receipts
    send("tap",x,y)
    step(40)
    assert(receipts==n+(delta or 1), "tap receipt at "..x..","..y)
end
set_tab(1)
App.splash=1.4
step(15)
assert(not frame)
step(20)
local stable = frame.revision
Draw.state.skipped = true
step(3)
assert(frame and frame.revision==stable, "duplicate update dropped the displayed frame")
step(21)
assert(not frame, "a stalled display still accepted input")
Draw.state.skipped = false
step(5)
tap(300,624,0) -- gap
tap(300,1094) -- Saved, empty
assert(App.tab==2)
tap(86,1140)
send("tap",300,760)
send("tap",300,760)
local n = receipts
step(40)
assert(receipts==n+1 and App.view=="detail" and current==B and App.row==2)
tap(320,1050,0) -- buy
tap(110,700,0) -- visit
tap(421,700)
assert(App.view=="plan")
tap(320,1090,0) -- tour
tap(66,110)
assert(App.col==3 and App.view=="detail")
send("back")
step(60)
assert(App.view=="list" and App.row==2)
tap(150,176)
assert(App.filter==2)
tap(300,300)
assert(current==C)
send("back")
step(30)
tap(58,176)
send("scroll",nil,nil,1)
step(50)
assert(App.row==2)
send("tap",300,450)
PROPERTIES[2]=A
step()
assert(App.view=="list")
PROPERTIES[2]=B
step(16)
send("tap",300,450)
physical="down"
step()
physical=nil
assert(App.row==3 and App.view=="list")
step(50)
send("tap",300,450)
held="accept"
step()
held=nil
assert(not frame and App.view=="list")
step(5)
send("tap",300,450)
shown=4
step()
assert(not frame and App.view=="list")
shown=9
step(5)
send("tap",300,450)
now+=1
step()
assert(not frame and App.view=="list")
App.screen="side"
step(8)
assert(not frame)
App.screen="glass"
owned.C=true
step(50)
tap(430,1140)
assert(App.tab==3)
tap(310,340,0) -- collect rent
tap(400,515)
assert(current==C and App.view=="detail")
tap(470,700)
assert(App.view=="works")
send("back")
step(30)
confirm={yes="Buy",fn=forbidden}
show("confirm")
step(30)
send("accept")
step(8)
assert(App.view=="confirm")
send("back")
step(30)
send("back")
step(30)
assert(App.view=="list")
send("back")
assert(not step() and not frame)

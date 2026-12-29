"""Runs both DCS scripts in Lua 5.1 against a pretend DCS and checks the packets. python dcs/test.py [out]"""
import pathlib, sys
from lupa.lua51 import LuaRuntime
here = pathlib.Path(__file__).parent
FAKE = r'''
sent, now, calls, allow = {}, 0, {}, { own = true, objects = true, sensors = true }
lfs = { currentdir = function() return "." end, writedir = function() return "." end }
log = { ERROR = 1, write = function(_, _, m) logged = (logged or "") .. m end }
package.loaded.socket = { udp = function() return { settimeout = function(_, s) assert(s == 0) end, setpeername = function(_, h, p) assert(h == "127.0.0.1" and p == 42674) end,
  send = function(_, s) assert(#s <= 8192, "too big: " .. #s) sent[#sent + 1] = s return #s end, close = function() end } end }
function LoIsOwnshipExportAllowed() return allow.own end function LoIsObjectExportAllowed() return allow.objects end function LoIsSensorExportAllowed() return allow.sensors end
function LoGetModelTime() return now end function LoGetMissionStartTime() return 28800 end function LoGetPilotName() return "Zoë\tTab" end function LoGetPlayerPlaneId() return 16777473 end
function object(i) return { Name = "FA-18C_hornet", Type = { level1 = 1, level2 = 1, level3 = 1, level4 = 280 }, Country = 2, CoalitionID = 2, Flags = { Human = i == 0 }, UnitName = "Unit " .. i, GroupName = "G", LatLongAlt = { Lat = 42 + i / 1000 + now / 1000, Long = 41.5, Alt = 5000 }, Heading = 1, Pitch = 0, Bank = -0.5 } end
function LoGetSelfData() return object(0) end
function LoGetWorldObjects(k) local t = {} if k then return t end for i = 0, 299 do t[16777473 + i] = object(i) end return t end
function LoGetAccelerationUnits() return { x = 0.1, y = 3.25, z = 0 } end function LoGetAngleOfAttack() return 0.1 end function LoGetIndicatedAirSpeed() return 200 end function LoGetTrueAirSpeed() return 260 end
function LoGetMachNumber() return 0.85 end function LoGetVerticalVelocity() return -3 end function LoGetAltitudeAboveGroundLevel() return 0 / 0 end
function LoGetTWSInfo() return { Mode = 1, Emitters = { { ID = 9, Azimuth = 0.5, Power = 0.7, Priority = 3, SignalType = "lock", Type = { level1 = 2, level2 = 16, level3 = 105, level4 = 30 } } } } end
function LoGetTargetInformation() return { { ID = 5, distance = 30000, position = { p = { x = 1, y = 2, z = 3 } }, flags = 1 } } end function LoGetLockedTargetInformation() return nil end
function LoGetSightingSystemInfo() return { radar_on = true, ScanZone = { size = { azimuth = 1 } } } end
function LoGetEngineInfo() return { RPM = { left = 90, right = 91 }, fuel_internal = 4000 } end function LoGetMechInfo() return { gear = { value = 0 } } end function LoGetSnares() return { chaff = 60, flare = 59 } end
function LoGetPayloadInfo() return { CurrentStation = 1, Cannon = { shells = 578 }, Stations = { { count = 1, weapon = { level1 = 4 } } } } end
function list_indication(i) return i == 3 and "-----\nRDR\n" .. string.rep("x", 9000) or i == 7 and "-----\nRWR_Priority\n" .. math.floor(now) or nil end function list_cockpit_params() return "A:1\nHMD_IN_RWR_THREAT_AZIMUTH_1:0.0" end
function get_param_handle(n) assert(n == "HMD_IN_RWR_THREAT_AZIMUTH_1") return { get = function() return math.floor(now) / 3 end } end
function LoGetMCPState() return { AutopilotOn = true, MasterWarning = false } end
function LoGetNavigationInfo() return { SystemMode = { master = "NAV", submode = "ROUTE" }, ACS = { mode = now < 5 and "FOLLOW_ROUTE" or "OFF", autothrust = 1 }, Requirements = { altitude = 7600 } } end
function LoGetVectorWindVelocity() return { x = 5, y = 0, z = -3 } end
function LoLoCoordinatesToGeoCoordinates(x, z) return { latitude = 42 + x / 1e5, longitude = 41 + z / 1e5 } end
function LoGeoCoordinatesToLoCoordinates(lon, lat) return { x = (lat - 42) * 1e5, y = 0, z = (lon - 41) * 1e5 } end
function LoGetAltitude(x, z) return x / 100 + z / 1000 end
function LoGetRoute() return { goto_point = { this_point_num = 2 }, route = { { this_point_num = 2, world_point = { x = 1000, y = 7600, z = 5 }, speed_req = 250, estimated_time = 90, point_action = "Turning Point" }, { this_point_num = 1, world_point = { x = 0, y = 10, z = 0 }, point_action = "TAKEOFF" } } } end
local function theirs(n) return function() calls[n] = (calls[n] or 0) + 1 end end
LuaExportStart, LuaExportStop, LuaExportAfterNextFrame = theirs("start"), theirs("stop"), theirs("after")
'''
def lua(name):
    L = LuaRuntime(encoding="utf-8", errors="replace") if False else LuaRuntime(encoding="utf-8")
    L.execute(FAKE); L.execute((here / name).read_text("utf-8")); return L
def packets(L): return [L.eval("sent")[i + 1] for i in range(L.eval("#sent"))]
def fly(L, seconds, start=0):
    for i in range(int(seconds * 60)): L.execute(f"now = {start + i / 60} LuaExportAfterNextFrame()")
def lines(L, key): return [l.split("\t") for p in packets(L) for l in p.split("\n") if l.split("\t")[0] == key]

L = lua("Export.lua"); L.execute("LuaExportStart()"); fly(L, 12); L.execute("LuaExportStop()")
assert L.eval("logged") is None, L.eval("logged")
assert L.eval("calls.start == 1 and calls.stop == 1 and calls.after == 720"), "other tools' callbacks still run"
P = packets(L); heads = [p.split("\n")[0].split("\t") for p in P]
assert [int(h[2]) for h in heads] == list(range(1, len(P) + 1)) and all(h[0] == "S1" for h in heads)
assert len({l[1] for l in lines(L, "I")}) == 300 and all(len(l) == 12 for l in lines(L, "I")) and all(len(l) == 8 for l in lines(L, "P"))
assert 110 <= len(lines(L, "F")) <= 125, len(lines(L, "F"))
K = lines(L, "K"); own = lambda k: [l for l in K if l[1] == k]
assert 340 <= len(own("g")) <= 365 and own("g")[0][2:] == ["0.1", "3.25", "0"], len(own("g"))
assert own("agl")[0] == ["K", "agl", ""] and own("emitter")[0][2:7] == ["9", "0.5", "0.7", "3", "2"] and own("wind")[0][2:] == ["5", "0", "-3"] and own("target")[0][6] == "7600"
E = lines(L, "E"); modes = [l[2:] for l in E if l[1] == "mode"]
assert modes[0] == ["NAV", "ROUTE", "FOLLOW_ROUTE", "1"] and ["NAV", "ROUTE", "OFF", "1"] in modes and len(modes) == 3, modes
assert [l for l in E if l[1] == "route"][0][2:] == ["1 42 41 10   TAKEOFF", "2 42.01 41.00005 7600 250 90 Turning_Point"], E[:3]
D = [l[2:] for l in E if l[1] == "display"]
T = [l for l in D if l[0] == "3"]
assert T[0][:2] == ["3", "1"] and T[1][:2] == ["3", "7001"] and (T[0][2] + T[1][2]).startswith("-----\\nRDR\\nxx") and len(T[0][2] + T[1][2]) == 9012, T
D = [l for l in D if l[0] == "7"]
assert 12 <= len(D) <= 14 and D[-1][2].endswith("\\n11"), D # read often enough to see every second
assert [l[2:] for l in E if l[1] == "values"][:3] == [["HMD_IN_RWR_THREAT_AZIMUTH_1=0"], ["HMD_IN_RWR_THREAT_AZIMUTH_1=0.3333"], ["HMD_IN_RWR_THREAT_AZIMUTH_1=0.6667"]]
assert not lines(L, "G"), "only when it is turned on"
assert lines(L, "M")[0][2] == "Zoë Tab" and lines(L, "Z")
if len(sys.argv) > 1: pathlib.Path(sys.argv[1]).write_bytes(b"\0\0\0".join(p.encode() for p in P))

L = lua("Export.lua"); L.execute("allow = {} LuaExportStart()"); fly(L, 3)
assert not lines(L, "P") and not lines(L, "K") and lines(L, "A")[0] == ["A", "0", "0", "0"], "a server that blocks everything"
L = lua("Export.lua"); L.execute("LoGetTWSInfo = function() error('boom') end LoGetPayloadInfo = nil LoGetRoute = nil list_indication = nil list_cockpit_params = nil LuaExportStart()"); fly(L, 3)
assert lines(L, "P") and own and "boom" in L.eval("logged") and L.eval("calls.after") == 180, "one broken reading leaves the rest alone"
assert sum("boom" in w[1] for w in lines(L, "W")) == 1, "the app hears about it once"
L = lua("Export.lua"); L.execute("function os.clock() return now end LuaExportStart()"); fly(L, 21)
C = [l[2:] for l in lines(L, "K") if l[1] == "cost"]
assert len(C) == 2 and 59 < float(C[0][2]) < 61, C
L = lua("Export.lua"); L.execute("os.clock = nil LuaExportStart()"); fly(L, 2)
assert lines(L, "P"), "no clock, no harm"

AGL = "function LoGetAltitudeAboveGroundLevel() return 5000 - (%s) end io = { open = function(p) assert(p:find('ground.txt', 1, true)) return { close = function() end } end } LuaExportStart()"
L = lua("Export.lua"); L.execute(AGL % "now / 10 + 50"); fly(L, 20); G = lines(L, "G")
assert L.eval("logged") is None and len(G) == len({(g[1], g[2]) for g in G}) > 100 and G[0][1:3] == ["630", "622"], (L.eval("logged"), len(G), G[:1])
r, c, h = int(G[7][1]), int(G[7][2]), list(map(int, G[7][3].split()))
want = lambda i: ((r * 16 + i // 16) / 240 - 42) * 1e3 + ((c * 16 + i % 16) / 240 - 41) * 1e2
assert len(h) == 256 and all(abs(h[i] - want(i)) <= 0.51 for i in range(256)), (h[:3], want(0))
L = lua("Export.lua"); L.execute(AGL % "900"); fly(L, 12)
L2 = lua("Export.lua"); L2.execute(AGL % "now / 10 + 50"); L2.execute("n = 0 local f = LoGetAltitude function LoGetAltitude(x, z) n = n + 1 if n > 1 then error('no ground') end return f(x, z) end"); fly(L2, 4)
assert L2.eval("n") == 2 and lines(L2, "P"), "a failure turns it off until the next look"
assert not lines(L, "G") and lines(L, "P"), "heights that don't fit the aircraft are not believed"

H = LuaRuntime(encoding="utf-8"); H.execute(FAKE + ' DCS = { getModelTime = function() return 7.5 end, getMissionName = function() return "Test" end, setUserCallbacks = function(c) cb = c end } net = { get_player_info = function(i) return i == 1 and "Me" or nil end }')
H.execute((here / "SortiescopeHook.lua").read_text("utf-8")); H.execute('cb.onSimulationStart() cb.onGameEvent("kill", 1, "FA-18C", 2, nil, "Su-27", 1, "AIM-120C") cb.onGameEvent("landing", 1, 5, "Kutaisi") cb.onGameEvent("chat", 1) cb.onSimulationStop()')
assert packets(H) == ["S1\thook\t1\nT\t7.5\nM\tmission\tTest", "S1\thook\t2\nT\t7.5\nE\tkill\tMe\tFA-18C\t2\t\tSu-27\t1\tAIM-120C", "S1\thook\t3\nT\t7.5\nE\tlanding\tMe\t5\tKutaisi", "S1\thook\t4\nT\t7.5\nE\tother\tchat"], packets(H)
print(f"lua ok: {len(P)} packets, {sum(map(len, P)) // 12 // 1024} KB/s with 300 objects, biggest {max(map(len, P))} bytes")
